use super::*;
use crate::{canvas_binding_ui::{property_row, wrapped_label}, insp_widgets as widgets, kit, theme_ext::pk};
use crate::canvas_preview::SpriteMaskSamplingFeedback;
use me_render::SpriteMaskIssue;
use me_render::sprite_assets::SpriteSampling;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(mask) = app.world.get::<SpriteMask2D>(owner) else { return };
    let editable = editable(state, owner);
    let open = !state.canvas_fields_folded.contains(FOLD);
    let check = widgets::component_header_checkable(tree, state, parent, FOLD, ENABLED, mask.enabled, Some((ICON, pk::IC_IMAGE)), "Sprite Mask", open, if editable { MENU } else { "" });
    gate(tree, check, editable);
    if !open { return; }
    let body = widgets::section_body(tree, "Fold_SpriteMask2DBody");
    tree.add_child(parent, body);
    let width = widgets::inspector_available_width(tree, body);
    widgets::compact_inspector_section(tree, body, width);
    let pad = tree.get(body).unwrap().style.pad.unwrap_or_default();
    let wrap = (width - pad[0] - pad[2]).max(32.0);

    source(tree, state, body, mask, editable, wrap);

    cutoff(tree, state, body, owner, mask, editable);
    let (effective, issue) = mask.effective_cutoff();
    if issue.is_some() || !(0.0..=1.0).contains(&mask.alpha_cutoff) {
        wrapped_label(tree, body, "SpriteMask2D_CutoffStatus", &format!("Authored cutoff {} uses {effective} in rendering.", mask.alpha_cutoff), pk::WARN, wrap);
    }
    for (id, title, value) in [(FLIP_X, "Flip X", mask.flip_x), (FLIP_Y, "Flip Y", mask.flip_y), (RANGE, "Sorting Range", mask.range_enabled)] {
        let row = property_row(tree, body, &format!("{id}Row"), title);
        let check = widgets::checkbox_box(tree, id, value);
        gate(tree, check, editable);
        tree.add_child(row, check);
    }
    if mask.range_enabled {
        for (layer, order, title, bound) in [(LOWER_LAYER, LOWER_ORDER, "Lower", &mask.lower), (UPPER_LAYER, UPPER_ORDER, "Upper", &mask.upper)] {
            let unknown = !SORTING_LAYERS_2D.iter().any(|(name, _)| *name == bound.sorting_layer);
            pick(tree, state, body, layer, &format!("{title} Layer"), &bound.sorting_layer, unknown.then_some((ic::CIRCLE_X, pk::ERR)), editable);
            let row = property_row(tree, body, &format!("{order}Row"), &format!("{title} Order"));
            number(tree, state, row, owner, order, &bound.order_in_layer.to_string(), editable);
        }
        if mask.effective_range() == Err(SpriteMaskIssue::SpriteMaskInvalidRange) {
            wrapped_label(tree, body, "SpriteMask2D_RangeStatus", "Invalid sorting range. Choose registered layers and set the lower bound before or equal to the upper bound.", pk::ERR, wrap);
        }
        let swap = kit::text_btn(tree, state, SWAP, None, "Swap Bounds", false, 24.0, false, false, pk::TEXT);
        gate(tree, swap, editable);
        tree.add_child(body, swap);
    }
}

pub(crate) fn interaction(tree: &mut UiTree, state: &EditorState, body: UiNodeId, owner: Entity, mode: SpriteMaskInteraction) {
    let caption = MODES.iter().find(|(value, _, _)| *value == mode).map_or("None", |(_, _, caption)| *caption);
    pick(tree, state, body, INTERACTION, "Mask Interaction", caption, None, editable(state, owner));
}

fn source(tree: &mut UiTree, state: &EditorState, body: UiNodeId, mask: &SpriteMask2D, editable: bool, wrap: f32) {
    let reference = mask.reference();
    if reference.is_empty() {
        let row = pick(tree, state, body, SOURCE, "Source", "None", None, editable);
        let ping = widgets::ping_icon_btn(tree, state, "SpriteMaskPingBtn", false, "No sprite assigned");
        tree.add_child(row, ping);
        return;
    }
    let hint = crate::canvas_preview::sprite_reference_label(mask.sprite_guid, &mask.sprite_path);
    let feedback = state.sprite_mask_samples.feedback(&reference);
    if matches!(feedback, SpriteMaskSamplingFeedback::Missing(_)) {
        let row = pick(tree, state, body, SOURCE, "Source", "Rebind Sprite…", Some((ic::CIRCLE_X, pk::ERR)), editable);
        let has_ref = mask.sprite_guid.is_some_and(|g| !g.is_zero()) || !mask.sprite_path.trim().is_empty();
        let ping = widgets::ping_icon_btn(tree, state, "SpriteMaskPingBtn", has_ref,
            if has_ref { "Locate Sprite in Project" } else { "Missing sprite asset" });
        tree.add_child(row, ping);
        wrapped_label(tree, body, "SpriteMask2D_SourceStatus", &format!("Missing Sprite Slice #{} ({hint})", mask.sprite_slice_id), pk::ERR, wrap);
        return;
    }
    let caption = source_caption(state, mask).unwrap_or_else(|| {
        let name = std::path::Path::new(&hint).file_name().unwrap_or_default().to_string_lossy();
        format!("{name} #{}", mask.sprite_slice_id)
    });
    let row = pick(tree, state, body, SOURCE, "Source", &caption, None, editable);
    let ping = widgets::ping_icon_btn(tree, state, "SpriteMaskPingBtn", true, "Locate Sprite in Project");
    tree.add_child(row, ping);
    let (status, color) = match feedback {
        SpriteMaskSamplingFeedback::Resolved { sampling: SpriteSampling::Atlas(_), .. } => ("Atlas".into(), pk::MUTED),
        SpriteMaskSamplingFeedback::Resolved { sampling: SpriteSampling::Source { .. }, .. } => ("Source texture".into(), pk::MUTED),
        SpriteMaskSamplingFeedback::Resolved { sampling: SpriteSampling::SourceFallback { reason, .. }, .. } => (format!("Source fallback · {reason}"), pk::WARN),
        _ => ("Sampling unresolved".into(), pk::MUTED),
    };
    wrapped_label(tree, body, "SpriteMask2D_Sampling", &status, color, wrap);
}

fn source_caption(state: &EditorState, mask: &SpriteMask2D) -> Option<String> {
    let source = crate::canvas_preview::resolve_sprite_source(state, mask.sprite_guid, &mask.sprite_path)?;
    let meta = crate::canvas_preview::asset_meta(&source)?;
    let (w, h) = image::image_dimensions(&source).ok()?;
    meta.sprite.region([w, h], mask.sprite_slice_id).ok()?;
    let name = source.file_name()?.to_string_lossy();
    if mask.sprite_slice_id == 0 { return Some(name.into_owned()); }
    let slice = meta.sprite.slices.iter().find(|slice| slice.id == mask.sprite_slice_id)?;
    Some(format!("{name} / {} #{}", slice.name, slice.id))
}

fn gate(tree: &mut UiTree, control: UiNodeId, editable: bool) {
    if !editable {
        let node = tree.get_mut(control).unwrap();
        node.kind = WidgetKind::Panel;
        node.style.hit_test_transparent = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn pick(tree: &mut UiTree, state: &EditorState, body: UiNodeId, id: &str, title: &str, caption: &str, lead: Option<(char, [f32; 4])>, editable: bool) -> UiNodeId {
    let row = property_row(tree, body, &format!("{id}Row"), title);
    let control = widgets::picker_field(tree, state, id, lead, caption, picker_active(state, id));
    tree.get_mut(control).unwrap().style.clip_children = true;
    gate(tree, control, editable);
    tree.add_child(row, control);
    row
}

fn number(tree: &mut UiTree, state: &EditorState, row: UiNodeId, owner: Entity, id: &str, value: &str, editable: bool) -> UiNodeId {
    let control = widgets::field_box(tree, id, editable && state.hovered == id);
    tree.get_mut(control).unwrap().style.clip_children = true;
    let display = if editable && state.canvas_controls.sprite_mask.number_owner == Some(owner) && keep_number_focus(state, id) {
        tree.get_mut(control).unwrap().style.border_color = if valid_number(id, &state.numeric_draft) { pk::PINK } else { pk::ERR };
        tree.spawn(format!("{id}::Draft"), WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone() },
            UiStyle { flex_grow: 1.0, height: Some(24.0), text_color: pk::HI, font_size: 12.0, ..Default::default() })
    } else { kit::text_grow(tree, format!("{id}::Value"), value, 12.0, pk::HI, FontKind::Sans) };
    tree.add_child(control, display);
    gate(tree, control, editable);
    tree.add_child(row, control);
    control
}

fn cutoff(tree: &mut UiTree, state: &EditorState, body: UiNodeId, owner: Entity, mask: &SpriteMask2D, editable: bool) {
    let drag = state.canvas_controls.sprite_mask.drag.get().filter(|drag| editable && drag.owner == owner);
    let fraction = drag.map_or_else(|| mask.effective_cutoff().0, |drag| drag.value);
    let row = property_row(tree, body, "SpriteMask2D_CutoffRow", "Alpha Cutoff");
    let slider = tree.spawn(CUTOFF, WidgetKind::Panel, UiStyle { direction: FlexDir::Row, align_items: Some(Align::Center), width: Some(0.0), flex_grow: 1.0, height: Some(24.0), ..Default::default() });
    let track = tree.spawn("SpriteMask2D_Cutoff::Track", WidgetKind::Panel, UiStyle { flex_grow: 1.0, height: Some(3.0), corner_radius: 1.5, fill_color: pk::INPUT_BORDER, ..Default::default() });
    tree.add_child(slider, track);
    gate(tree, slider, editable);
    tree.add_child(row, slider);
    widgets::slider_marks(tree, slider, fraction);
    let cutoff = drag.map_or_else(|| mask.alpha_cutoff.to_string(), |drag| format!("{:.4}", drag.value));
    let input = number(tree, state, row, owner, CUTOFF_VALUE, &cutoff, editable);
    let style = &mut tree.get_mut(input).unwrap().style;
    style.width = Some(67.0);
    style.flex_grow = 0.0;
    style.flex_shrink = 0.0;
}
