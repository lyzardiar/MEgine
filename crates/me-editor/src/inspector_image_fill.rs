//! Canvas Image Inspector rows and editor-only fill guides.

use crate::inspector_2d::{action, number, picker, swatch};
use crate::inspector_image_fill_actions as actions;
use crate::insp_widgets::{checkbox_box, compact_inspector_section, field_box, inspector_available_width, picker_field};
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use crate::{canvas_binding_ui, canvas_preview, kit};
use me_base::SpriteDrawMode;
use me_scene::{UiImage, prefab_image_fill::{PrefabImageFillField as Field, prefab_image_fill_overrides}};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) mod alpha;
pub(crate) mod checks;
pub(crate) mod guide;
#[cfg(test)]
mod tests;

const SPRITE: &str = "UiImgSpritePickBtn";
const LOCATE: &str = "UiImgPingAssetBtn";
const ASPECT: &str = "UiImgPreserveAspectToggle";

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, image: &UiImage, template: Option<&UiImage>, preview_amount: Option<f32>, mask_enabled: bool, alpha_unavailable: bool) {
    let width = inspector_available_width(tree, body);
    compact_inspector_section(tree, body, width);
    let mut source = source(state, image);
    if mask_enabled && image.sprite_guid.is_none() && image.sprite_path.is_empty() {
        source.label = "None (Unassigned — Mask Fail-Closed)".into();
    }
    let row = canvas_binding_ui::property_row(tree, body, "UiImgSpritePickBtnRow", "Source Image");
    let chip = picker_field(tree, state, SPRITE, source.missing.then_some((ic::CIRCLE_X, pk::ERR)), &source.label,
        state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(SPRITE));
    if source.missing { tree.set_style(chip, UiStyle { border_color: pk::ERR, ..tree.get(chip).unwrap().style }); }
    tree.add_child(row, chip);
    action(tree, state, if width < 260.0 { body } else { row }, LOCATE, "Locate");
    picker(tree, state, body, actions::DRAW_MODE, "Draw Mode", &format!("{:?}", image.draw_mode));

    let filled = image.draw_mode == SpriteDrawMode::Filled;
    if filled {
        let mut overrides = [false; 4];
        if let Some(template) = template {
            for field in prefab_image_fill_overrides(template.fill, image.fill) { overrides[field as usize] = true; }
        }
        let fill = image.fill.normalized();
        let method = picker(tree, state, body, actions::METHOD, "Fill Method", actions::METHOD_NAMES[fill.method as usize]);
        if overrides[Field::Method as usize] { mark(tree, method, "UiImgFillMethodPickBtnRow::lbl"); }
        let origin = picker(tree, state, body, actions::ORIGIN, "Fill Origin", actions::origin_names(fill.method)[usize::from(fill.origin)]);
        if overrides[Field::Origin as usize] { mark(tree, origin, "UiImgFillOriginPickBtnRow::lbl"); }
        amount_row(tree, state, body, width, preview_amount.unwrap_or(fill.amount), overrides[Field::Amount as usize]);
        if actions::radial(fill.method) {
            let row = check(tree, body, actions::CLOCKWISE, "Clockwise", fill.clockwise);
            if overrides[Field::Clockwise as usize] { mark(tree, row, "UiImgFillClockwiseToggleRow::Label"); }
        }
    }

    swatch(tree, state, body, "OpenColor_UiImage", "Color", image.color);
    if image.draw_mode == SpriteDrawMode::Simple { number(tree, state, body, "UiImageRadius", "Corner Radius", image.corner_radius); }
    if source.size.is_some() && (filled || image.draw_mode == SpriteDrawMode::Simple) { check(tree, body, ASPECT, "Preserve Aspect", image.preserve_aspect); }
    check(tree, body, "UiImgRaycastToggle", "Raycast Target", image.raycast_target);
    alpha::build(tree, state, body, image, width, alpha_unavailable);
    check(tree, body, "UiImgClipToggle", "Clip Children", image.clip_children);
    if filled && image.clip_children {
        let inner = inner_width(tree, body, width);
        canvas_binding_ui::wrapped_label(tree, body, "UiImgFilledClipHint", "Clips descendants to full RectTransform bounds (independent of Fill Amount)", pk::MUTED, inner);
    }
    let focused = state.canvas_controls.focus.as_deref().filter(|&id| actions::is_control(id) && id != actions::SLIDER);
    let control = tree.iter().find_map(|(id, node)| (Some(node.name.as_str()) == focused && matches!(node.kind, WidgetKind::Button { .. })).then_some(id));
    if let Some(id) = control {
        let style = tree.get(id).unwrap().style;
        tree.set_style(id, UiStyle { border_color: if source.missing && tree.get(id).unwrap().name == SPRITE { pk::ERR } else { pk::PINK }, border_width: 1.0, ..style });
    }
}

fn inner_width(tree: &UiTree, body: UiNodeId, width: f32) -> f32 {
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    (if width.is_finite() { width } else { 320.0 } - left - right).max(0.0)
}

fn check(tree: &mut UiTree, body: UiNodeId, id: &str, title: &str, value: bool) -> UiNodeId {
    let row = kit::row(tree, format!("{id}Row"), 24.0, 6.0, [0.0; 2]);
    let control = checkbox_box(tree, id, value);
    tree.set_style(control, UiStyle { width: Some(20.0), height: Some(20.0), ..tree.get(control).unwrap().style });
    let label = kit::text_grow(tree, format!("{id}Row::Label"), title, 12.0, pk::TEXT, FontKind::Sans);
    tree.add_child(row, control);
    tree.add_child(row, label);
    tree.add_child(body, row);
    row
}

fn mark(tree: &mut UiTree, row: UiNodeId, label: &str) {
    let label = tree.iter().find_map(|(id, node)| (node.name == label).then_some(id));
    if let Some(label) = label { tree.set_style(label, UiStyle { text_color: pk::HI, ..tree.get(label).unwrap().style }); }
    let parent = tree.get(row).and_then(|node| node.parent).filter(|&id| tree.get(id).is_some_and(|node| node.name.ends_with("RowGroup"))).unwrap_or(row);
    let stripe = tree.spawn("UiImageFill::Override", WidgetKind::Panel, UiStyle { absolute_pos: Some([-4.0, 2.0]), width: Some(2.0), height: Some(18.0),
        fill_color: pk::IC_CANVAS, corner_radius: 0.0, hit_test_transparent: true, ..Default::default() });
    tree.add_child(parent, stripe);
}

fn amount_row(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, amount: f32, overridden: bool) {
    let inner = inner_width(tree, body, width);
    let narrow = width < 260.0;
    let number_width = if narrow { 64.0 } else { 56.0 };
    let label_width = if narrow { (inner - number_width - 6.0).max(0.0) } else if width < 300.0 { 76.0 } else { 96.0 };
    let row = kit::row(tree, "UiImgFillAmountRow", 24.0, 6.0, [0.0; 2]);
    let label = kit::text(tree, "UiImgFillAmountRow::Label", "Fill Amount", 12.0, pk::TEXT, FontKind::Sans, Some(label_width));
    tree.add_child(row, label);
    tree.add_child(body, row);
    if overridden { mark(tree, row, "UiImgFillAmountRow::Label"); }
    if !narrow { slider(tree, row, state, (inner - label_width - number_width - 12.0).max(20.0), amount); }

    let active = actions::draft_active(state);
    let invalid = active && actions::draft_value(&state.numeric_draft).is_none();
    let id = actions::NUMBER;
    let input = field_box(tree, id, state.hovered == id);
    let style = tree.get(input).unwrap().style;
    let border_color = if invalid { pk::ERR } else if active || state.canvas_controls.focus.as_deref() == Some(actions::AMOUNT) { pk::PINK } else { style.border_color };
    tree.set_style(input, UiStyle { width: Some(number_width), flex_grow: 0.0, flex_shrink: 0.0, clip_children: true, border_color, ..style });
    number_content(tree, state, input, id, &format!("{amount:.2}"), active, number_width);
    tree.add_child(row, input);
    if narrow { slider(tree, body, state, inner, amount); }
    if invalid && state.canvas_controls.image_fill.show_error {
        canvas_binding_ui::wrapped_label(tree, body, "UiImgFillAmountError", "Enter a finite number between 0 and 1", pk::ERR, inner);
    }
}

fn number_content(tree: &mut UiTree, state: &EditorState, input: UiNodeId, id: &str, value: &str, active: bool, number_width: f32) {
    let text = if active {
        let (prefix, suffix) = state.numeric_draft.split_at(actions::draft_cursor(state));
        let value = format!("{prefix}{}{suffix}", state.ime_preedit);
        let caret_x = kit::measure(&format!("{prefix}{}", state.ime_preedit), 12.0, FontKind::Mono);
        let caret = tree.spawn(format!("{id}::Caret"), WidgetKind::Panel, UiStyle { absolute_pos: Some([(8.0 + caret_x).min(number_width - 5.0), 5.0]),
            width: Some(1.0), height: Some(14.0), fill_color: pk::HI, corner_radius: 0.0, hit_test_transparent: true, ..Default::default() });
        tree.add_child(input, caret);
        tree.spawn(format!("{id}::Draft"), WidgetKind::TextInput { value, placeholder: String::new(), focused: true, ime_preedit: String::new() },
            UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(16.0), font: FontKind::Mono, font_size: 12.0, text_color: pk::HI, ..Default::default() })
    } else { kit::text_grow(tree, format!("{id}::Value"), value, 12.0, pk::HI, FontKind::Mono) };
    tree.add_child(input, text);
}

fn slider(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, amount: f32) {
    let id = actions::SLIDER;
    let focused = state.canvas_controls.focus.as_deref() == Some(id);
    let control = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { width: Some(w), height: Some(20.0), flex_shrink: 0.0, corner_radius: 0.0, align_items: Some(Align::Center), ..Default::default() });
    let slot = tree.spawn(format!("{id}::Content"), WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 1.0]), width: Some(w),
        height: Some(18.0), hit_test_transparent: true, ..Default::default() });
    tree.add_child(control, slot);
    if focused {
        let ring = tree.spawn(format!("{id}::Focus"), WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(w),
            height: Some(20.0), border_color: pk::PINK, border_width: 1.0, corner_radius: 0.0, hit_test_transparent: true, ..Default::default() });
        tree.add_child(control, ring);
    }
    for (name, [x, y, width, height], fill_color, radius) in [
        ("Track", [0.0, 7.0, w, 4.0], pk::INPUT_BORDER, 0.0), ("Fill", [0.0, 7.0, w * amount, 4.0], pk::PINK, 0.0),
        ("Handle", [(w - 12.0).max(0.0) * amount, 3.0, 12.0, 12.0], pk::HI, 6.0),
    ] {
        let part = tree.spawn(format!("{id}::{name}"), WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(width),
            height: Some(height), fill_color, corner_radius: radius, hit_test_transparent: true, ..Default::default() });
        tree.add_child(slot, part);
    }
    tree.add_child(parent, control);
}

struct Source { label: String, size: Option<[u32; 2]>, missing: bool }

fn source(state: &EditorState, image: &UiImage) -> Source {
    let (guid, hint, slice) = (image.sprite_guid, image.sprite_path.as_str(), image.sprite_slice_id);
    if guid.is_none() && hint.is_empty() && slice == 0 { return Source { label: "None (Solid Quad)".into(), size: None, missing: false }; }
    let path = canvas_preview::resolve_sprite_source(state, guid, hint);
    let reference = canvas_preview::sprite_reference_label(guid, hint);
    let filename = path.as_deref().unwrap_or_else(|| std::path::Path::new(&reference)).file_name().and_then(|name| name.to_str()).unwrap_or("Sprite");
    let missing = || Source { label: format!("Missing ({filename})"), size: None, missing: true };
    let Some((dimensions, meta)) = path.as_deref().and_then(|path| {
        let (w, h) = image::ImageReader::open(path).ok()?.into_dimensions().ok()?;
        Some(([w, h], canvas_preview::asset_meta(path)?))
    }) else { return missing(); };
    let Ok(region) = meta.sprite.region(dimensions, slice) else {
        return if slice == 0 { missing() } else { Source { label: format!("Missing Slice #{slice} ({filename})"), size: None, missing: true } };
    };
    if state.missing_sprite_references.contains(&(guid, hint.to_owned(), slice)) { return missing(); }
    let label = meta.sprite.slices.iter().find(|part| slice != 0 && part.id == slice)
        .map_or_else(|| filename.to_owned(), |part| format!("{filename} / {} #{slice}", part.name));
    Source { label, size: Some([region.rect_px[2], region.rect_px[3]]), missing: false }
}
