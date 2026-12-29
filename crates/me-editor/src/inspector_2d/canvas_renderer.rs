//! One renderer per graphic owner. Legacy graphics inherit both defaults until edited.
use crate::{
    canvas_ops, insp_widgets, inspector_2d_actions::object_locked, kit, state::EditorState, theme_ext::pk,
};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{
    CanvasComponentEdit, CanvasRendererSettings, TransientSceneEntity, UiImage, UiRawImage, UiText,
};
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};

pub(crate) const FOLD: &str = "Fold_CanvasRenderer";
// Prefab focus and override strips use the stable row, input uses a generation-bound button.
pub(crate) const CULL_ROW: &str = "CanvasRendererCullTransparentMesh";
pub(crate) const MASK_ROW: &str = "CanvasRendererMaskable";

fn graphic(world: &World, entity: Entity) -> bool {
    world.get::<UiImage>(entity).is_some()
        || world.get::<UiRawImage>(entity).is_some()
        || world.get::<UiText>(entity).is_some()
}

fn editable(state: &EditorState, world: &World, entity: Entity) -> bool {
    state.inspected_entity() == Some(entity)
        && state.audio.deferred.is_none()
        && crate::inspector_panel::asset_lock::selected_preview(state).is_none()
        && !state.is_playing
        && !state.is_paused
        && state.code.debugger.paused.is_none()
        && world.get::<TransientSceneEntity>(entity).is_none()
        && !object_locked(state, world, entity)
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, world: &World, entity: Entity) {
    if !graphic(world, entity) {
        return;
    }
    let Some(body) = super::section(
        tree,
        state,
        parent,
        FOLD,
        "Canvas Renderer",
        ic::LAYOUT_GRID,
        pk::IC_CANVAS,
    ) else {
        return;
    };
    let width = insp_widgets::inspector_available_width(tree, body);
    insp_widgets::compact_inspector_section(tree, body, width);
    let style = &mut tree.get_mut(body).unwrap().style;
    style.gap = 1.0;
    let [left, _, right, _] = style.padding_sides();
    style.pad = Some([left, 2.0, right, 4.0]);

    let enabled = editable(state, world, entity);
    let settings = world
        .get::<CanvasRendererSettings>(entity)
        .copied()
        .unwrap_or_default();
    let color = if enabled { pk::TEXT } else { pk::MUTED };
    let font_size = if width < 230.0 { 11.0 } else { 12.0 };
    let caption_width = kit::measure("Cull Transparent Mesh", font_size, FontKind::SansSemibold).ceil() + 3.0;
    for (id, label, checked) in [
        (CULL_ROW, "Cull Transparent Mesh", settings.cull_transparent_mesh),
        (MASK_ROW, "Maskable", settings.maskable),
    ] {
        let row = kit::row(tree, id, 22.0, 5.0, [0.0; 2]);
        let caption = kit::text(
            tree,
            format!("{id}::lbl"),
            label,
            font_size,
            color,
            FontKind::Sans,
            Some(caption_width),
        );
        let command = format!("{id}_{}", entity.to_bits());
        let check = insp_widgets::checkbox_control(tree, &command, checked, enabled);
        tree.get_mut(check).unwrap().accessible_label =
            Some(format!("{label}: {}", if checked { "on" } else { "off" }));
        tree.add_child(row, caption);
        tree.add_child(row, check);
        tree.add_child(body, row);
    }
}

fn target(id: &str) -> Option<(&str, u64)> {
    let (row, owner) = id.rsplit_once('_')?;
    if !matches!(row, CULL_ROW | MASK_ROW) {
        return None;
    }
    Some((row, owner.parse().ok()?))
}

pub(crate) fn tab_control(id: &str) -> bool {
    id == FOLD || target(id).is_some()
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some((row, owner)) = target(id) else {
        return false;
    };
    let Some(entity) = state.inspected_entity().filter(|e| e.to_bits() == owner) else {
        return true;
    };
    if state.canvas_fields_folded.contains(FOLD)
        || !graphic(&app.world, entity)
        || !editable(state, &app.world, entity)
    {
        return true;
    }
    let mut settings = app
        .world
        .get::<CanvasRendererSettings>(entity)
        .copied()
        .unwrap_or_default();
    let label = if row == CULL_ROW {
        settings.cull_transparent_mesh = !settings.cull_transparent_mesh;
        "Toggle Cull Transparent Mesh"
    } else {
        settings.maskable = !settings.maskable;
        "Toggle Canvas Renderer Maskable"
    };
    canvas_ops::edit_components(
        state,
        app,
        entity,
        label,
        [CanvasComponentEdit::CanvasRenderer(Some(settings))],
    );
    true
}
