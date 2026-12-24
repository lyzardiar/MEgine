use super::*;
use crate::{insp_widgets::{property_message, section_body}, inspector_skinned_3d::button, kit, mesh_inspector::*, theme_ext::pk};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let draft = draft(state);
    let dirty = draft.is_some_and(Draft::dirty);
    let preview = draft.is_some() && h > PREVIEW_HDR_H + PREVIEW_VP_H + PREVIEW_FOOT_H + 140.0;
    let preview_layout = preview.then(|| PreviewDrawerLayout::new(state, w, h - 140.0, false));
    let preview_h = preview_layout.map_or(0.0, PreviewDrawerLayout::height);
    let panel = UiStyle { direction: FlexDir::Column, gap: 0.0, width: Some(w), flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() };
    let outer = tree.spawn("InspectorOuter", WidgetKind::Panel, UiStyle { height: Some(h), fill_color: crate::inspector_style::SURFACE, clip_children: true, ..panel });
    let title = kit::row(tree, "MaterialAssetHeader", 32.0, 6.0, [10.0, 10.0]);
    let icon = kit::icon(tree, "MaterialAssetHeader::icon", ic::CIRCLE, 15.0, pk::PINK);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let label = kit::text_grow(tree, "MaterialAssetHeader::name", &format!("{}{}", if dirty { "* " } else { "" }, name), 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(title, icon);
    tree.add_child(title, label);
    tree.add_child(outer, title);
    let targets = state.inspected_entities();
    let target = state.inspected_entity().filter(|_| state.check_mesh_targets(app, targets).is_ok());
    let use_mesh = draft.is_some() && target.is_some();
    let body_h = (h - preview_h - 64.0 - if use_mesh { 28.0 } else { 0.0 }).max(1.0);
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { height: Some(body_h), clip_children: true, ..panel });
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, -state.insp_scroll.max(0.0)]), ..panel });
    tree.add_child(outer, body);
    tree.add_child(body, content);
    let sec = section_body(tree, "InspMaterialBody");
    tree.add_child(content, sec);
    if let Some(draft) = draft {
        if let Some(error) = &draft.error { property_message(tree, sec, "MaterialAssetError", error, pk::ERR); }
        if legacy(path) { property_message(tree, sec, "MaterialLegacy", "Legacy material. Save As creates a project material.", pk::MUTED); }
        material_properties(tree, state, sec, &draft.preview(), Some(&draft.data.maps));
    } else if let Some(Err(error)) = state.material_assets.entries.get(path) {
        property_message(tree, sec, "MaterialAssetError", &format!("Cannot read material. {error}"), pk::ERR);
    }
    if let Some(e) = target.filter(|_| use_mesh) {
        let row = kit::row(tree, "MaterialAssetTarget", 28.0, 0.0, [8.0, 8.0]);
        let name = if targets.len() > 1 { format!("{} Meshes", targets.len()) }
            else { app.world.get::<SceneName>(e).map_or_else(|| "Selected Mesh".into(), |name| name.0.clone()) };
        button(tree, state, row, "MaterialAssetUse", &format!("Copy to {name}"), w - 16.0, false, pk::HI);
        tree.add_child(outer, row);
    }
    let bar = kit::row(tree, "MaterialAssetActions", 32.0, 4.0, [8.0, 8.0]);
    let apply = draft.is_some() && !legacy(path);
    let columns = if apply { 3.0 } else if draft.is_some() { 2.0 } else { 1.0 };
    let width = (w - 12.0) / columns - 4.0;
    if draft.is_some() { button(tree, state, bar, "MaterialAssetSaveAs", "Save As", width, false, pk::HI); }
    button(tree, state, bar, "MaterialAssetRevert", if dirty { "Revert" } else { "Reload" }, width, false, pk::TEXT);
    if apply {
        let id = button(tree, state, bar, "MaterialAssetApply", "Apply", width, dirty, if dirty { pk::HI } else { pk::MUTED });
        if !dirty { tree.get_mut(id).unwrap().kind = WidgetKind::Panel; }
    }
    tree.add_child(outer, bar);
    if let Some(layout) = preview_layout {
        let mesh = state.inspected_entity().and_then(|e| app.world.get::<MeshRenderer>(e)).map_or(1, |m| m.mesh_id);
        let meta = resolve_mesh_meta(state, mesh);
        attach_dual_preview_drawer(tree, outer, state, meta.as_ref(), layout);
    }
    outer
}
