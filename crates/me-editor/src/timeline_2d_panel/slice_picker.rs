//! Source and stable subasset picker, using the editor's Sprite texture presentation.
use super::*;
use std::path::Path;
use me_base::AssetGuid;
use me_ui::UiRect;

pub(crate) const FIRST_THUMBNAIL: u32 = 0x1000_0000;
pub(crate) const PICKER_THUMBNAIL: u32 = 0x8000_0000;
const IDS_PER_ASSET: u32 = 65_536;

pub(crate) fn thumbnail_id(state: &EditorState, guid: AssetGuid, slice: u32) -> Option<u32> {
    let (index, meta) = if let Some((_, source)) = state.project_sprite_sources.iter().find(|(_, source)| source.guid == guid) {
        let index = source.index as u32;
        let ordinal = if slice == 0 { 0 } else { 1 + source.slices.iter().position(|s| s.id == slice)? as u32 };
        return thumbnail_view_id(index, ordinal);
    } else {
        state.asset_index.iter().enumerate().filter(|(_, entry)| !entry.is_dir && crate::canvas_ops::image_asset(&entry.path))
            .find_map(|(index, entry)| {
                let meta = crate::canvas_preview::asset_meta(&entry.path)?;
                (meta.guid == guid).then_some((index, meta))
            })?
    };
    let ordinal = if slice == 0 { 0 } else { 1 + meta.sprite.slices.iter().position(|s| s.id == slice)? as u32 };
    thumbnail_view_id(index as u32, ordinal)
}

fn thumbnail_view_id(index: u32, ordinal: u32) -> Option<u32> {
    if ordinal >= IDS_PER_ASSET { return None; }
    FIRST_THUMBNAIL.checked_add(index.checked_mul(IDS_PER_ASSET)?)?.checked_add(ordinal).filter(|id| *id < PICKER_THUMBNAIL)
}

pub(crate) fn thumbnail(state: &EditorState, id: u32) -> Option<(&Path, u32)> {
    let code = (id & !PICKER_THUMBNAIL).checked_sub(FIRST_THUMBNAIL)?;
    let path = state.asset_index.get((code / IDS_PER_ASSET) as usize)?.path.as_path();
    let ordinal = (code % IDS_PER_ASSET) as usize;
    let slice = if ordinal == 0 { 0 } else {
        crate::canvas_preview::asset_meta(path)?.sprite.slices.get(ordinal - 1)?.id
    };
    Some((path, slice))
}

pub(crate) fn attach_picker(tree: &mut UiTree, root: UiNodeId, state: &EditorState, width: f32, height: f32) {
    use crate::workspace::{find_rect, TITLE_H, STATUS_H};
    let Some(trigger) = state.anim2d.slice_picker_anchor.as_deref().filter(|_| !state.is_playing) else { return };
    let Some(transport) = find_rect(tree, "Tl2dTransport") else { return };
    let anchor = find_rect(tree, trigger).or_else(|| find_rect(tree, "Timeline2dRuler")).unwrap_or(transport);
    let toolbar_bottom = find_rect(tree, "Tl2dMetadata").map_or(transport.y + transport.height, |rect| rect.y + rect.height);
    let gap = 4.0;
    let w = (width - 2.0 * gap).clamp(0.0, 416.0);
    let x = anchor.x.clamp(gap, (width - w - gap).max(gap));
    let spaces = [(TITLE_H + gap, transport.y - gap), (toolbar_bottom + gap, height - STATUS_H - gap)];
    let mut clear = spaces.to_vec();
    for (_, node) in tree.iter() {
        let bounds = if matches!(node.name.as_str(), "SceneToolsOverlay" | "SceneViewOverlay") {
            node.computed_rect
        } else if node.name.starts_with("Anim2dPreviewBanner_")
            && let (Some([x, y]), Some(width), Some(height)) = (node.style.absolute_pos, node.style.width, node.style.height)
        {
            UiRect { x, y, width, height }
        } else { continue };
        if x >= bounds.x + bounds.width || x + w <= bounds.x { continue; }
        let (top, bottom) = (bounds.y - gap, bounds.y + bounds.height + gap);
        clear = clear.into_iter().flat_map(|(start, end)| [(start, end.min(top)), (start.max(bottom), end)])
            .filter(|&(start, end)| end > start).collect();
    }
    let Some((y, rows)) = [&clear[..], &spaces].into_iter().find_map(|spaces| {
        [2, 1].into_iter().find_map(|rows| picker_y(anchor, spaces, picker_height(rows)).map(|y| (y, rows)))
    }) else { return };
    let path = tl::source_path(state);
    let meta = path.and_then(crate::canvas_preview::asset_meta);
    let query = state.anim2d.slice_filter.to_lowercase();
    let mut slices = Vec::new();
    if let Some(meta) = &meta {
        slices.push((0, "Full Rect"));
        slices.extend(meta.sprite.slices.iter().map(|slice| (slice.id, slice.name.as_str())));
        slices.retain(|(id, name)| name.to_lowercase().contains(&query) || format!("#{id}").contains(&query));
    }
    let columns = (w / 73.0).floor().max(1.0) as usize;
    let per_page = columns * rows;
    let page = state.anim2d.slice_page.min(slices.len().saturating_sub(1) / per_page);
    let popover = tree.spawn("Popover_Tl2dSpriteSlicePicker", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(picker_height(rows)), fill_color: pk::POPOVER,
        border_color: pk::INPUT_BORDER, border_width: 1.0, corner_radius: 3.0, overlay: true, ..Default::default()
    });
    tree.add_child(root, popover);
    let step = header_step(rows);
    let [title, source, filter] = [("Tl2dSlicePickerTitle", 0.0), ("Tl2dSlicePickerSource", 1.0), ("Tl2dSlicePickerFilter", 2.0)].map(|(id, i)| {
        let bar = row(tree, popover, id, 2.0 + i * step, w - 2.0);
        tree.set_style(bar, UiStyle { height: Some(step - 1.0), ..tree.get(bar).unwrap().style });
        bar
    });
    text(tree, title, "Tl2dSlicePickerTitle::label", "Sprite Slice Picker", CYAN, Some(140.0));
    button(tree, state, title, "Btn_Tl2dCloseSlicePicker", "Close", pk::MUTED);
    let source_name = path.and_then(Path::file_name).map_or("Choose Sprite…".into(), |name| short(&name.to_string_lossy(), 24));
    button(tree, state, source, "Tl2dSourcePick", &format!("{source_name} ▾"), pk::HI);
    field(tree, state, source, "Input_Tl2dSourceFilter", 111.0, if state.anim2d.source_filter.is_empty() { "Search Sources" } else { &state.anim2d.source_filter });
    field(tree, state, filter, "Input_Tl2dSliceFilter", 120.0, if state.anim2d.slice_filter.is_empty() { "Filter Slice Name / #" } else { &state.anim2d.slice_filter });
    if page > 0 { button(tree, state, filter, "Btn_Tl2dSlicePrev", "◂", pk::TEXT); }
    if (page + 1) * per_page < slices.len() { button(tree, state, filter, "Btn_Tl2dSliceNext", "▸", pk::TEXT); }
    for (i, (id, name)) in slices.into_iter().skip(page * per_page).take(per_page).enumerate() {
        let control = format!("Tl2dPickSlice_{id}");
        let tile = block(tree, popover, &control, [6.0 + (i % columns) as f32 * 73.0, 3.0 + 3.0 * step + (i / columns) as f32 * 61.0, 69.0, 58.0],
            if state.hovered == control { STEP } else { pk::INPUT });
        if let Some(view_id) = meta.as_ref().and_then(|meta| thumbnail_id(state, meta.guid, id)) {
            let preview = tree.spawn(format!("{control}::thumbnail"), WidgetKind::ViewportSlot { view_id: view_id | PICKER_THUMBNAIL, title: String::new() },
                UiStyle { absolute_pos: Some([7.0, 3.0]), width: Some(54.0), height: Some(27.0), ..Default::default() });
            tree.add_child(tile, preview);
        }
        let label = block(tree, tile, &format!("{control}::nameBox"), [3.0, 30.0, 66.0, 15.0], pk::CLEAR);
        text(tree, label, &format!("{control}::name"), &short(name, 10), pk::TEXT, None);
        let label = block(tree, tile, &format!("{control}::idBox"), [3.0, 43.0, 66.0, 14.0], pk::CLEAR);
        text(tree, label, &format!("{control}::id"), &format!("#{id}"), CYAN, None);
    }
    let footer = row(tree, popover, "Tl2dSlicePickerBatch", picker_height(rows) - 30.0, w - 2.0);
    text(tree, footer, "Tl2dSlicePickerBatch::step", "Step Interval", pk::MUTED, None);
    field(tree, state, footer, "Input_Tl2dInterval", 37.0, &state.anim2d.step_interval().to_string());
    text(tree, footer, "Tl2dSlicePickerBatch::unit", "ticks", pk::MUTED, None);
    if let Some(meta) = meta.filter(|meta| !meta.sprite.slices.is_empty()) {
        button(tree, state, footer, "Btn_Tl2dBatchAppendSlices", "Append All Slices", CYAN);
        let end = state.anim2d.selection.and_then(|key| key.tick).unwrap_or(0).saturating_add(((meta.sprite.slices.len() - 1) as u32).saturating_mul(state.anim2d.step_interval()));
        if tl::clip(state).is_some_and(|clip| end > clip.duration_ticks) {
            text(tree, footer, "Tl2dSlicePickerBatch::extend", &format!("→ {end} ticks"), pk::WARN, None);
        }
    }
}

fn header_step(rows: usize) -> f32 { if rows == 1 { 23.0 } else { 27.0 } }

fn picker_height(rows: usize) -> f32 { 35.0 + 3.0 * header_step(rows) + rows as f32 * 61.0 }

fn picker_y(anchor: UiRect, spaces: &[(f32, f32)], height: f32) -> Option<f32> {
    let above = anchor.y - 4.0;
    let below = anchor.y + anchor.height + 4.0;
    spaces.iter().copied().flat_map(|(start, end)| {
        let before = end.min(above);
        let after = start.max(below);
        [(before - start >= height).then_some((above - before, before - height)),
            (end - after >= height).then_some((after - below, after))]
    }).flatten().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, y)| y)
}
