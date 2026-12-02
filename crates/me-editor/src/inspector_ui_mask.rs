//! UiMask Inspector and Hierarchy presentation.

use super::{inspector_ui_mask_actions as actions, inspector_ui_mask_diag as diag};
use crate::{canvas_ops::rgba, insp_widgets::{self, component_header_checkable, field_box}, kit, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{RectMask2D, RectTransform, SceneName, UiImage, UiMask};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let Some(&mask) = app.world.get::<UiMask>(entity) else { return };
    let width = insp_widgets::inspector_available_width(tree, parent);
    let width = if width.is_finite() { width.max(32.0) } else { 260.0 };
    let open = !state.canvas_fields_folded.contains(actions::FOLD);
    let title = if mask.show_mask_graphic { "Mask" } else if width < 260.0 { "Mask · Hide" } else { "Mask · Hide Graphic" };
    component_header_checkable(tree, state, parent, actions::FOLD, "Chk_UiMaskEnabled", mask.enabled, Some((actions::SCAN, pk::INFO)), title, open, actions::MENU);
    if !open { return; }
    let body = tree.spawn("Fold_UiMaskBody", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 4.0, pad: Some([8.0, 2.0, 8.0, 8.0]), flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, body);
    let mut form = Form { tree, state, inner: width - 16.0, stacked: width < 310.0 };
    insp_widgets::checkbox_row(form.tree, body, "Chk_UiMaskShowGraphic", "Show Mask Graphic", mask.show_mask_graphic);
    let image = app.world.get::<UiImage>(entity);
    let explanation = if mask.show_mask_graphic { "ColorWrites::ALL renders the image and writes Stencil8." }
        else if image.is_some_and(|image| image.raycast_target) { "ColorWrites::empty() hides the image and writes Stencil8. Opaque pixels still receive rays and scroll." }
        else { "ColorWrites::empty() hides the image and writes Stencil8." };
    form.text(body, "UiMaskShowGraphic::Hint", explanation, pk::MUTED, form.inner);
    form.cutoff(body, entity, mask, width < 260.0);

    let status = diag::status(state, app, entity, mask);
    let source_card = form.card(body, "UiMaskSourceCard", false);
    let state_label = if status.gate.is_some() { "Closed".into() } else if !status.active { "Bypass".into() }
        else if width < 260.0 { "Active".into() } else { format!("Active · d={}", status.ancestors.len() + 1) };
    form.text(source_card, "UiMaskSourceCard::Title", &format!("Source · UI Image   [{state_label}]"), pk::HI, form.inner - 12.0);
    let source_width = form.inner - 12.0;
    if let (Some(image), Ok(source)) = (image, &status.source) {
        let filename = source.path.file_name().unwrap_or_default().to_string_lossy();
        let name = crate::canvas_preview::asset_meta(&source.path)
            .and_then(|meta| meta.sprite.slices.into_iter().find(|slice| slice.id == image.sprite_slice_id)).map_or_else(|| "Whole".to_owned(), |slice| slice.name);
        let file = fit(&filename, source_width);
        let label = format!("{file} / {name} #{} ({}×{}, {:?})", image.sprite_slice_id, source.region.rect_px[2], source.region.rect_px[3], source.region.filter_mode);
        form.text(source_card, "UiMaskSourceCard::Sprite", &label, pk::TEXT, source_width);
        let aspect = if image.preserve_aspect { " · Preserve Aspect (letterbox Alpha = 0)" } else { "" };
        form.text(source_card, "UiMaskSourceCard::Mapping", &format!("Mapping: {:?}{aspect}", image.draw_mode), pk::MUTED, source_width);
        if app.world.get::<RectMask2D>(entity).is_some_and(|mask| mask.enabled) {
            form.text(source_card, "UiMaskSourceCard::Intersection", "Intersects same-entity RectMask2D (+0 stencil).", pk::INFO, source_width);
        }
        form.buttons(source_card, "UiMaskSourceCard::Actions", &[("Btn_UiMaskOpenSpritePicker", "Select Sprite…"), ("Btn_UiMaskRevealUiImage", "Jump to UI Image"), ("Btn_UiMaskLocateSprite", "Locate")], false);
    } else if let Err(gate) = &status.source {
        let text = match (gate, image) {
            (diag::Gate::Broken, Some(image)) => format!("Missing Sprite Slice #{}", image.sprite_slice_id),
            _ => gate.tip().to_owned(),
        };
        form.text(source_card, "UiMaskSourceCard::Status", &text, pk::WARN, source_width);
    }
    form.diagnostics(body, app, entity, mask, image, &status);
}

fn fit(value: &str, width: f32) -> String {
    let mut out = value.to_owned();
    if kit::measure(&out, 11.0, FontKind::Sans) <= width { return out; }
    while !out.is_empty() && kit::measure(&format!("{out}…"), 11.0, FontKind::Sans) > width { out.pop(); }
    format!("{out}…")
}

struct Form<'a> { tree: &'a mut UiTree, state: &'a EditorState, inner: f32, stacked: bool }

impl Form<'_> {
    fn text(&mut self, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
        let text = crate::inspector_canvas_controls::wrap_caption(text, width);
        let label = kit::text(self.tree, id, &text, 11.0, color, FontKind::Sans, Some(width));
        self.tree.set_style(label, UiStyle { height: Some(15.0 * text.lines().count().max(1) as f32), clip_children: true, ..self.tree.get(label).unwrap().style });
        self.tree.add_child(parent, label);
    }

    fn card(&mut self, parent: UiNodeId, id: &str, diag: bool) -> UiNodeId {
        let pad = if diag { 7.0 } else { 6.0 };
        let card = self.tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 4.0, pad: Some([pad, 5.0, pad, 5.0]),
            border_width: 1.0, border_color: pk::LINE, fill_color: pk::INPUT, corner_radius: 4.0, ..Default::default() });
        self.tree.add_child(parent, card);
        card
    }

    fn buttons(&mut self, parent: UiNodeId, group: &str, buttons: &[(&str, &str)], diag: bool) {
        let width = self.inner - if diag { 14.0 } else { 12.0 };
        let stacked = self.stacked || buttons.iter().map(|(_, label)| kit::measure(label, 11.0, FontKind::Sans) + 12.0).sum::<f32>() + 4.0 * buttons.len().saturating_sub(1) as f32 > width;
        let list = self.tree.spawn(group, WidgetKind::Panel, UiStyle { direction: if stacked { FlexDir::Column } else { FlexDir::Row }, gap: 4.0, ..Default::default() });
        self.tree.add_child(parent, list);
        for &(id, label) in buttons { self.button(list, id, label, if stacked { width } else { kit::measure(label, 11.0, FontKind::Sans) + 12.0 }); }
    }

    fn button(&mut self, row: UiNodeId, id: &str, label: &str, width: f32) {
        let button = self.tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            width: Some(width), height: Some(24.0), border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 4.0,
            fill_color: if self.state.hovered == id { pk::HOVER } else { pk::INPUT }, align_items: Some(Align::Center), justify: Some(Align::Center),
            clip_children: true, flex_shrink: 0.0, ..Default::default()
        });
        let text = kit::text(self.tree, format!("{id}::Label"), &fit(label, width - 8.0), 11.0, pk::TEXT, FontKind::Sans, None);
        self.tree.add_child(button, text);
        self.tree.add_child(row, button);
    }

    fn cutoff(&mut self, body: UiNodeId, entity: Entity, mask: UiMask, narrow: bool) {
        let value = me_ui::image_mask::effective_alpha_cutoff(mask.alpha_cutoff);
        let row = kit::row(self.tree, "UiMaskCutoff::Row", 24.0, 6.0, [0.0; 2]);
        self.tree.add_child(body, row);
        let label = kit::text(self.tree, "UiMaskCutoff::Label", "Alpha Cutoff", 11.0, pk::TEXT, FontKind::Sans, Some(if narrow { self.inner - 70.0 } else { 82.0 }));
        self.tree.add_child(row, label);
        let field = field_box(self.tree, actions::NUMBER, self.state.hovered == actions::NUMBER);
        let focused = self.state.numeric_field.as_deref() == Some(actions::FIELD) && self.state.canvas_controls.mask_number_owner.get() == Some(entity);
        let flash = self.state.canvas_controls.mask_flash.is_some_and(|(owner, until)| owner == entity && until > std::time::Instant::now());
        let display = if focused { self.state.numeric_draft.clone() } else { format!("{value:.2}") };
        let mut style = self.tree.get(field).unwrap().style;
        style.width = Some(64.0);
        style.flex_grow = 0.0;
        if flash || focused && actions::parse_cutoff(&display).is_none() { style.border_color = pk::ERR; }
        self.tree.set_style(field, style);
        let number = kit::text(self.tree, "CanvasEdit_UiMaskAlphaCutoff::Value", &display, 11.0, pk::TEXT, FontKind::Mono, None);
        self.tree.add_child(field, number);
        let width = if narrow { self.inner } else { self.inner - 158.0 };
        let slider = self.tree.spawn(actions::SLIDER, WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle { width: Some(width), height: Some(24.0), flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(if narrow { body } else { row }, slider);
        self.tree.add_child(row, field);
        for (id, x, y, w, h, tint) in [
            ("Track", 0.0, 10.0, width, 4.0, pk::INPUT_BORDER),
            ("Fill", 0.0, 10.0, width * value, 4.0, pk::INFO),
            ("Thumb", ((width - 8.0) * value).max(0.0), 8.0, 8.0, 8.0, pk::HI),
        ] {
            let line = self.tree.spawn(format!("UiMaskCutoffSlider::{id}"), WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h),
                absolute_pos: Some([x, y]), corner_radius: 0.0, fill_color: tint, hit_test_transparent: true, ..Default::default() });
            self.tree.add_child(slider, line);
        }
        let pass = (1..=255).find(|&sample| me_ui::image_mask::mask_alpha_passes(sample as f32 / 255.0, value)).unwrap_or(255);
        let text = if value == 0.0 { "τ = 0.00: Pass u8 1..=255 · A_sprite = 0 (u8 = 0 & out-of-bounds) is STILL rejected".into() }
            else { format!("Pass: A_sprite > 0 and ≥ {value:.2} (u8 {pass}..=255 · rejects 0..={})", pass - 1) };
        self.text(body, "UiMaskCutoff::Predicate", &text, if value == 0.0 { pk::WARN } else { pk::TEXT }, self.inner);
        self.text(body, "UiMaskCutoff::AlphaSource", "Uses raw Sprite Alpha only (ignores UI Image tint and CanvasGroup Alpha).", pk::MUTED, self.inner);
    }
}

#[path = "inspector_ui_mask/cards.rs"]
mod cards;
#[cfg(test)]
#[path = "inspector_ui_mask/tests.rs"]
mod tests;

pub(crate) fn hierarchy_badge(tree: &mut UiTree, row: UiNodeId, id: &str, state: &EditorState, app: &App, entity: Entity, narrow: bool) {
    let Some(&mask) = app.world.get::<UiMask>(entity) else { return };
    let status = diag::status(state, app, entity, mask);
    let (long, short, widths, colors) = match (status.active, status.gate, mask.show_mask_graphic) {
        (false, _, _) => ("ImgMask", "IM", [50.0, 20.0], [0x23272EFF, 0x4B5263FF, 0x7F8796FF]),
        (_, Some(diag::Gate::Depth), _) => ("!ImgMask", "!IM", [56.0, 26.0], [0x3B1D22FF, 0xF04D58FF, 0xFF8E96FF]),
        (_, Some(_), _) => ("!ImgMask", "!IM", [56.0, 26.0], [0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF]),
        (_, None, false) => ("ImgMask·Hide", "IM∅", [80.0, 26.0], [0x1B2738FF, 0x5AA9FFFF, 0xA5D6FFFF]),
        _ => ("ImgMask", "IM", [50.0, 20.0], [0x162C3DFF, 0x38BDF8FF, 0x79C0FFFF]),
    };
    let [fill_color, border_color, text_color] = colors.map(rgba);
    let node = kit::text(tree, format!("{id}::UiMaskBadge"), if narrow { short } else { long }, 10.0, text_color, FontKind::Mono, Some(widths[usize::from(narrow)]));
    tree.set_style(node, UiStyle { height: Some(15.0), fill_color, border_color, border_width: 1.0, corner_radius: 5.0,
        text_align: TextAlign::Center, flex_shrink: 0.0, ..tree.get(node).unwrap().style });
    tree.add_child(row, node);
}

pub(crate) fn reveal_image(tree: &mut UiTree, state: &EditorState) -> bool {
    let Some(owner) = state.canvas_controls.mask_reveal_image.take() else { return false };
    if state.inspected_entity() != Some(owner) { return false; }
    let find = crate::workspace::find_rect;
    let Some((field, body)) = find(tree, "Fold_UiImage").zip(find(tree, "InspectorBody")) else { return false };
    let Some((content, node)) = tree.iter().find(|(_, n)| n.name == "InspectorContent") else { return false };
    let style = node.style;
    let offset = (-style.absolute_pos.unwrap_or_default()[1] + field.y - body.y).max(0.0);
    state.script_ui.reveal_scroll.set(Some(offset));
    tree.set_style(content, UiStyle { absolute_pos: Some([0.0, -offset]), ..style });
    true
}
