//! PinK Inspector for authored Light2D and ShadowCaster2D components.

use crate::insp_widgets::{checkbox_row, color_swatch_btn, component_header_checkable, field_box, fmt_num, inspector_available_width, picker_field, prop_row, section_body, FIELD_H};
use crate::kit;
use crate::lighting_2d_actions as actions;
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::{Light2D, Light2DKind, Light2DIssue, ShadowCaster2D, ShadowShape2D, SortingLayerMask2D, SpriteRenderer, SORTING_LAYERS_2D};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

#[cfg(test)]
mod shadow_tests;

pub(crate) const VERTEX_ROW_H: f32 = 26.0;
pub(crate) const VERTEX_LIST_H: f32 = 160.0;
const SELECTED: [f32; 4] = crate::theme_ext::hex(0x49313A);

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    if let Some(light) = app.world.get::<Light2D>(entity) {
        let open = !state.canvas_fields_folded.contains("Fold_Light2D");
        component_header_checkable(tree, state, parent, "Fold_Light2D", "Chk_Light2dEnabled", light.enabled, Some(actions::light_icon(light.kind)), "Light 2D", open, "CompMenu_Light2D");
        if open { let body = section(tree, parent, "Light2dBody"); build_light(tree, app, state, body, entity, light); }
    }
    if let Some(caster) = app.world.get::<ShadowCaster2D>(entity) {
        let open = !state.canvas_fields_folded.contains("Fold_ShadowCaster2D");
        component_header_checkable(tree, state, parent, "Fold_ShadowCaster2D", "Chk_Shadow2dEnabled", caster.enabled, Some((ic::SQUARE, pk::IC_CANVAS)), "Shadow Caster 2D", open, "CompMenu_ShadowCaster2D");
        if open { let body = section(tree, parent, "Shadow2dBody"); build_caster(tree, app, state, body, entity, caster); }
    }
}

pub(crate) fn renderer_mode(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, sprite: &SpriteRenderer) {
    let missing = (sprite.sprite_guid.is_some() || !sprite.sprite_path.is_empty() || sprite.sprite_slice_id != 0)
        && state.missing_sprite_references.contains(&(sprite.sprite_guid, sprite.sprite_path.clone(), sprite.sprite_slice_id));
    if missing { note(tree, body, "Renderer2dMissing", "Missing Sprite · diagnostic checker stays Unlit", pk::PINK); }
    light_mode(tree, app, state, body, "Seg_Renderer2dLightMode", &sprite.sorting_layer, sprite.light_mode.is_lit(), true,
        (!missing).then(|| crate::inspector_sorting_group::light_root(&app.world, entity)).flatten());
    if !sprite.light_mode.is_lit() { return; }
    let (scale, issue) = sprite.effective_normal_scale();
    let row = property(tree, body, "SpriteNormalScale", "Normal Scale");
    slider(tree, row, "Slider_SpriteNormalScale", scale / 2.0, pk::PINK, true);
    fixed_input(tree, state, row, "SpriteNormalScale", sprite.normal_scale);
    if let Some(issue) = issue {
        note(tree, body, "SpriteNormalScaleHint", &format!("{issue}. Effective scale: {scale:.2}. Enter 0.00 to 2.00 to repair."), pk::WARN);
    } else if scale == 0.0 {
        note(tree, body, "SpriteNormalScaleHint", "0.00: E_flat planar lighting short-circuit", pk::MUTED);
    }
    let albedo = crate::canvas_preview::resolve_sprite_source(state, sprite.sprite_guid, &sprite.sprite_path);
    let (label, color) = crate::sprite_importer::normal_map::renderer_label(state, albedo.as_deref(), sprite);
    note(tree, body, "Lbl_SpriteNormalBinding", &label, color);
    button(tree, state, body, "Btn_SpriteOpenImporter", "Open Importer", false, pk::IC_CANVAS, albedo.is_some());
}

pub(crate) fn light_mode(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, id: &str, sorting_layer: &str, lit: bool, enabled: bool, root: Option<(String, &str)>) {
    let row = property(tree, body, id, "Light Mode");
    button(tree, state, row, &format!("{id}_Lit"), "Lit", lit, pk::PINK, enabled);
    button(tree, state, row, &format!("{id}_Unlit"), "Unlit", !lit, pk::PINK, enabled);
    if !lit { return; }
    let active: Vec<_> = actions::lights(&app.world).filter(|(e, l)| actions::active(app, *e, l)).collect();
    let sorting_layer = root.as_ref().map_or(sorting_layer, |(_, layer)| *layer);
    if let Some((name, _)) = root { note(tree, body, &format!("{id}::root"), &format!("Lit via root SortingGroup '{name}' (layer '{sorting_layer}')."), if active.is_empty() { pk::WARN } else { pk::INFO }); }
    if active.is_empty() {
        note(tree, body, "Renderer2dStatus", "Zero-Light Passthrough active: renders at 100% albedo until a Light 2D is enabled.", pk::MUTED);
    } else {
        let bit = me_render::lighting_2d::sorting_layer_bit(sorting_layer);
        if !active.iter().any(|(_, l)| l.intensity > 0.0 && l.color.iter().any(|v| *v > 0.0) && l.target_sorting_layers.bits() & bit != 0) {
            note(tree, body, "Renderer2dStatus", &format!("Sorting layer '{sorting_layer}' receives 0 light (renders pitch black)."), pk::WARN);
        }
    }
}

fn build_light(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, light: &Light2D) {
    let row = property(tree, body, "Seg_Light2dKind", "Light Type");
    for (id, label, kind, color) in [
        ("Seg_Light2dKind_Global", "Global", Light2DKind::Global, pk::IC_CANVAS),
        ("Seg_Light2dKind_Point", "Point", Light2DKind::Point, pk::IC_LIGHT),
        ("Seg_Light2dKind_Spot", "Spot", Light2DKind::Spot, crate::theme_ext::hex(0xFBBF24)),
        ("Seg_Light2dKind_Freeform", "Freeform", Light2DKind::Freeform, crate::theme_ext::hex(0xA78BFA)),
    ] {
        button(tree, state, row, id, label, light.kind == kind, color, true);
    }
    let row = property(tree, body, "Light2dColor", "Color (sRGB)");
    let [r, g, b] = light.color.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 1.0 });
    let swatch = color_swatch_btn(tree, state, "Btn_Light2dColorSwatch", [r, g, b, 1.0]);
    tree.add_child(row, swatch);
    input(tree, state, row, "Light2dColorHex", &actions::hex(light.color));
    let row = property(tree, body, "Light2dIntensity", "Intensity");
    slider(tree, row, "Slider_Light2dIntensity", light.intensity / actions::MAX_LIGHT_INTENSITY, pk::PINK, true);
    input(tree, state, row, "Light2dIntensity", &fmt_num(light.intensity));
    if light.intensity == 0.0 && actions::active(app, entity, light) {
        let card = card(tree, body, "Light2dBlackBase", pk::IC_CANVAS);
        note(tree, card, "Light2dBlackBaseText", "Pitch-Black Base Light (0.0 radiance, pipeline active)", pk::IC_CANVAS);
    }
    if light.kind == Light2DKind::Global {
        let is_dir = light.directional_global_normal().is_some();
        note(tree, body, "Light2dGlobalNormalHeader", "Global Normal Direction", pk::IC_CANVAS);
        let row = property(tree, body, "Seg_Light2dGlobalMode", "Normal Mode");
        button(tree, state, row, "Btn_Light2dGlobalAmbient", "Ambient [0,0,1]", !is_dir, pk::IC_CANVAS, true);
        button(tree, state, row, "Btn_Light2dGlobalDirectional", "Directional", is_dir, pk::IC_LIGHT, true);
        if is_dir {
            for (id, label, value) in [
                ("Light2dGlobalNormalX", "Dir X", light.global_normal_dir[0]),
                ("Light2dGlobalNormalY", "Dir Y", light.global_normal_dir[1]),
                ("Light2dGlobalNormalZ", "Dir Z", light.global_normal_dir[2]),
            ] {
                let row = property(tree, body, id, label);
                fixed_input(tree, state, row, id, value);
            }
        }
    }
    if matches!(light.kind, Light2DKind::Point | Light2DKind::Spot) {
        note(tree, body, "Light2dRadial", "Radial Attenuation", pk::IC_CANVAS);
        if inspector_available_width(tree, body) < 260.0 {
            pair(tree, state, body, ["Light2dInnerRadius", "Light2dOuterRadius"], "Radii (Inner / Outer)", [light.inner_radius, light.outer_radius]);
        } else {
            for (id, label, value) in [("Light2dInnerRadius", "Inner Radius", light.inner_radius), ("Light2dOuterRadius", "Outer Radius", light.outer_radius)] {
                let row = property(tree, body, id, label);
                input(tree, state, row, id, &fmt_num(value));
            }
        }
        if light.kind == Light2DKind::Spot {
            let row = property(tree, body, "Light2dInnerAngle", "Inner Angle (°)");
            slider(tree, row, "Slider_Light2dInnerAngle", light.inner_angle_deg / 360.0, pk::PINK, true);
            fixed_input(tree, state, row, "Light2dInnerAngle", light.inner_angle_deg);
            let row = property(tree, body, "Light2dOuterAngle", "Outer Angle (°)");
            slider(tree, row, "Slider_Light2dOuterAngle", (light.outer_angle_deg - 1.0) / 359.0, pk::PINK, true);
            fixed_input(tree, state, row, "Light2dOuterAngle", light.outer_angle_deg);
        }
        let row = property(tree, body, "Light2dHeight", "Height (Z)");
        slider(tree, row, "Slider_Light2dHeight", (light.height - 0.05) / 9.95, pk::PINK, true);
        fixed_input(tree, state, row, "Light2dHeight", light.height);
        note(tree, body, "Light2dHeightHint", "Height sets the incidence angle. Radial falloff uses XY distance.", pk::MUTED);
        if let Some(scale) = actions::transform(&app.world, entity).map(actions::xy_scale) {
            if light.outer_radius * scale <= 1e-5 { note(tree, body, "Light2dWorldR", "World radius ~0: point quad skipped", pk::WARN); }
            else if (scale - 1.0).abs() > 1e-5 {
                note(tree, body, "Light2dWorldR", &format!("World R: [{:.2}, {:.2}]", light.inner_radius * scale, light.outer_radius * scale), pk::MUTED);
            }
        }
        let row = property(tree, body, "Light2dFalloff", "Falloff Exponent");
        slider(tree, row, "Slider_Light2dFalloff", (light.falloff_exponent - 0.1) / 15.9, pk::PINK, true);
        input(tree, state, row, "Light2dFalloff", &fmt_num(light.falloff_exponent));
        curve(tree, body, light);
    } else if light.kind == Light2DKind::Freeform {
        note(tree, body, "Light2dFreeformHeader", "Freeform Polygon", pk::IC_CANVAS);
        let row = property(tree, body, "Light2dFalloffDistance", "Falloff Distance");
        slider(tree, row, "Slider_Light2dFalloffDistance", light.falloff_distance / 512.0, pk::PINK, true);
        fixed_input(tree, state, row, "Light2dFalloffDistance", light.falloff_distance);
        let row = property(tree, body, "Light2dFalloff", "Falloff Exponent");
        slider(tree, row, "Slider_Light2dFalloff", (light.falloff_exponent - 0.1) / 15.9, pk::PINK, true);
        input(tree, state, row, "Light2dFalloff", &fmt_num(light.falloff_exponent));
        let row = property(tree, body, "Light2dHeight", "Height (Z)");
        slider(tree, row, "Slider_Light2dHeight", (light.height - 0.05) / 9.95, pk::PINK, true);
        fixed_input(tree, state, row, "Light2dHeight", light.height);
        note(tree, body, "Light2dFreeformVerts", &format!("Vertices: {} / 64", light.shape_vertices.len()), pk::MUTED);
        let row = property(tree, body, "Light2dFreeformActions", "Shape");
        button(tree, state, row, "Btn_Light2dFreeformAddVert", "Add Vertex", false, pk::IC_CANVAS, light.shape_vertices.len() < 64);
        button(tree, state, row, "Btn_Light2dFreeformReset", "Reset Square", false, pk::TEXT, true);
    }
    if light.kind != Light2DKind::Global {
        note(tree, body, "Light2dHardShadows", "2D Shadows", pk::IC_CANVAS);
        checkbox_row(tree, body, "Chk_Light2dShadowsEnabled", "Cast Shadows", light.shadows_enabled);
        let row = property(tree, body, "Light2dShadowStrength", "Shadow Strength");
        slider(tree, row, "Slider_Light2dShadowStrength", light.shadow_strength, pk::PINK, light.shadows_enabled);
        if light.shadows_enabled { input(tree, state, row, "Light2dShadowStrength", &fmt_num(light.shadow_strength)); }
        else { note(tree, row, "Light2dShadowStrengthLocked", &fmt_num(light.shadow_strength), pk::DIM); }
        if light.shadows_enabled {
            let row = property(tree, body, "Light2dShadowSoftness", "Shadow Softness");
            slider(tree, row, "Slider_Light2dShadowSoftness", light.shadow_softness / 2.0, pk::PINK, true);
            fixed_input(tree, state, row, "Light2dShadowSoftness", light.shadow_softness);
        }
    } else if app.world.get::<me_scene::PrefabInstanceNode>(entity).is_some_and(|node| node.overridden_fields.contains("light_2d.height")) {
        let row = property(tree, body, "Light2dHeight", "Point Height");
        note(tree, row, "Light2dHeightReadonly", &fmt_num(light.height), pk::DIM);
    }
    mask(tree, state, body, "Light2d", &light.target_sorting_layers);
    if let Err(issue) = light.validate() {
        let card = card(tree, body, "Light2dDiagnostic", pk::ERR);
        if issue == Light2DIssue::Radii {
            note(tree, card, "Light2dInvalidRadii", &format!("Invalid radii: Inner ({:.2}), Outer ({:.2}). Light is disabled.", light.inner_radius, light.outer_radius), pk::ERR);
            button(tree, state, card, "Btn_Light2dSwapRadii", "Swap Radii", false, pk::IC_CANVAS, true);
            button(tree, state, card, "Btn_Light2dClampRadii", "Clamp Inner to Outer", false, pk::TEXT, true);
        } else {
            note(tree, card, "Light2dInvalid", &format!("Light disabled: {issue}"), pk::ERR);
            button(tree, state, card, "Btn_Light2dRepair", "Repair Light Parameters", false, pk::IC_CANVAS, true);
        }
    }
    if light.target_sorting_layers.bits() == 0 && light.enabled {
        let card = card(tree, body, "Light2dEmptyMask", pk::IC_CANVAS);
        note(tree, card, "Light2dEmptyText", "Empty layer mask: activates dark 2D lighting without lighting any layer.", pk::IC_CANVAS);
        button(tree, state, card, "Btn_Light2dSelectAll", "Select All 5 Layers", false, pk::IC_CANVAS, true);
        button(tree, state, card, "Btn_Light2dDisable", "Disable Light", false, pk::TEXT, true);
    }
}

fn build_caster(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, caster: &ShadowCaster2D) {
    let row = property(tree, body, "Shadow2dCasterShape", "Caster Shape");
    dropdown(tree, state, row, "Drop_Shadow2dShape", actions::SHAPES[actions::shape_index(&caster.shape)]);
    let sprite = actions::sprite_bounds(state, &app.world, entity);
    match &caster.shape {
        ShadowShape2D::Rect { size, offset } => {
            pair(tree, state, body, ["Shadow2dRectW", "Shadow2dRectH"], "Size (W / H)", *size);
            pair(tree, state, body, ["Shadow2dOffsetX", "Shadow2dOffsetY"], "Offset (X / Y)", *offset);
            button(tree, state, body, "Btn_Shadow2dMatchSprite", "Match Sprite Size", false, pk::IC_CANVAS, sprite.is_some());
            if let Some(issue) = crate::lighting_2d_geometry::caster_issue(state, &app.world, entity, caster) {
                let card = card(tree, body, "Shadow2dInvalidRect", pk::ERR);
                note(tree, card, "Shadow2dInvalidRectText", &issue, pk::ERR);
                let matrix = actions::transform(&app.world, entity).unwrap_or_default();
                if matches!(crate::lighting_2d_geometry::rect_world(*size, *offset, matrix), Err(me_base::shadow_2d::ShadowPolygonError::InvalidTransform))
                    && caster.validate().is_ok()
                {
                    flatten_button(tree, state, card);
                } else {
                    button(tree, state, card, "Btn_Shadow2dResetRect", "Switch to Rect (1×1)", false, pk::IC_CANVAS, true);
                }
            }
        }
        ShadowShape2D::SpriteBounds => match crate::lighting_2d_geometry::sprite_local_bounds(state, &app.world, entity) {
            Ok(bounds) => {
                let matrix = actions::transform(&app.world, entity).unwrap_or_default();
                if let Err(issue) = me_render::lighting_2d::shadow_rect_world(bounds, matrix) {
                    let card = card(tree, body, "Shadow2dInvalidBounds", pk::ERR);
                    note(tree, card, "Shadow2dBoundsIssue", &format!("{issue}. Shadow skipped."), pk::ERR);
                    if issue == me_base::shadow_2d::ShadowPolygonError::InvalidTransform { flatten_button(tree, state, card); }
                } else {
                    let size = bounds[1] - bounds[0];
                    let mode = app.world.get::<SpriteRenderer>(entity).unwrap().draw_mode;
                    note(tree, body, "Lbl_Shadow2dSpriteBounds", &format!("Live Bounds: {:.2} × {:.2} · {mode:?}", size.x, size.y), pk::MUTED);
                }
            }
            Err(reason) => missing_source(tree, state, body, reason, app.world.get::<SpriteRenderer>(entity).is_none()),
        },
        ShadowShape2D::Polygon { vertices } => polygon(tree, app, state, body, entity, vertices, sprite.is_some()),
        ShadowShape2D::TilemapSolidCells => {
            let chunks = crate::lighting_2d_geometry::tilemap_outlines(&app.world, entity).map(|outlines| outlines.chunks());
            let (loops, revision) = chunks.map_or((0, 0), |chunks| (chunks.values().map(|chunk| chunk.rings.len()).sum(), chunks.values().map(|chunk| chunk.revision).max().unwrap_or(0)));
            note(tree, body, "Lbl_Shadow2dTilemapStats", &format!("Merged Loops: {loops} · Revision: {revision}"), pk::MUTED);
            if let Some(reason) = crate::lighting_2d_geometry::caster_issue(state, &app.world, entity, caster) { missing_source(tree, state, body, &reason, false); }
        }
    }
    checkbox_row(tree, body, "Chk_Shadow2dSelfShadows", "Self Shadows", caster.self_shadows);
    mask(tree, state, body, "Shadow2d", &caster.target_sorting_layers);
}

fn flatten_button(tree: &mut UiTree, state: &EditorState, card: UiNodeId) {
    button(tree, state, card, "Btn_Shadow2dFlatten", "Flatten Rotation to Z-Only", false, pk::TEXT, true);
}

fn missing_source(tree: &mut UiTree, state: &EditorState, body: UiNodeId, message: &str, add_sprite: bool) {
    let card = card(tree, body, "Shadow2dSourceWarning", pk::WARN);
    note(tree, card, "Shadow2dSourceText", message, pk::WARN);
    button(tree, state, card, "Btn_Shadow2dResetRect", "Switch to Rect (1×1)", false, pk::IC_CANVAS, true);
    if add_sprite { button(tree, state, card, "Add2D_Sprite", "+ Add SpriteRenderer", false, pk::TEXT, true); }
}

fn polygon(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, vertices: &[[f32; 2]], has_sprite: bool) {
    let editing = state.lighting_gizmo.polygon == Some(entity);
    button(tree, state, body, "Btn_Shadow2dEditPoly", if editing { "Finish Editing Polygon" } else { "Edit Polygon in Scene 2D" }, editing, pk::PINK, true);
    let status = crate::lighting_2d_geometry::polygon_world(vertices, actions::transform(&app.world, entity).unwrap_or_default());
    if let Err(issue) = status {
        let card = card(tree, body, "Shadow2dInvalidPoly", pk::ERR);
        note(tree, card, "Shadow2dPolyIssue", &format!("Invalid polygon: {issue}. Shadow skipped."), pk::ERR);
        button(tree, state, card, "Btn_Shadow2dResetBox", "Reset to Unit Box", false, pk::PINK, true);
        let mut merged = vertices.to_vec();
        actions::clean_vertices(&mut merged);
        button(tree, state, card, "Btn_Shadow2dMerge", "Merge Duplicate Points", false, pk::IC_CANVAS, merged.len() != vertices.len());
        if matches!(issue, me_base::shadow_2d::ShadowPolygonError::InvalidTransform) {
            flatten_button(tree, state, card);
        }
    } else {
        button(tree, state, body, "Btn_Shadow2dResetBox", "Reset Box", false, pk::TEXT, true);
        note(tree, body, "Shadow2dWinding", &format!("Vertices: {} / 64 · Winding: World CCW", vertices.len()), pk::MUTED);
    }
    button(tree, state, body, "Btn_Shadow2dFromSprite", "From Sprite", false, pk::IC_CANVAS, has_sprite);
    let rows = vertices.len().min(64);
    let total = rows as f32 * VERTEX_ROW_H;
    let scroll = state.lighting_poly_scroll.clamp(0.0, (total - VERTEX_LIST_H).max(0.0));
    let list = tree.spawn("List_Shadow2dPolyVerts", WidgetKind::Panel, UiStyle { height: Some(total.min(VERTEX_LIST_H)), clip_children: true, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(body, list);
    for (i, [x, y]) in vertices.iter().copied().take(rows).enumerate() {
        let y_pos = i as f32 * VERTEX_ROW_H - scroll;
        if !(-FIELD_H..VERTEX_LIST_H).contains(&y_pos) { continue; }
        let row = kit::row(tree, format!("Shadow2dPolyVert_{i}"), FIELD_H, 3.0, [2.0, 2.0]);
        tree.set_style(row, UiStyle { absolute_pos: Some([0.0, y_pos]), width: Some((inspector_available_width(tree, body) - 32.0).max(80.0)), ..tree.get(row).unwrap().style });
        tree.add_child(list, row);
        note(tree, row, &format!("Shadow2dVertIndex_{i}"), &format!("#{i}"), pk::MUTED);
        input(tree, state, row, &format!("Shadow2dVertex_{i}_X"), &fmt_num(x));
        input(tree, state, row, &format!("Shadow2dVertex_{i}_Y"), &fmt_num(y));
        button(tree, state, row, &format!("Btn_Shadow2dMid_{i}"), "+", false, pk::IC_CANVAS, vertices.len() < 64);
        button(tree, state, row, &format!("Btn_Shadow2dDel_{i}"), "×", false, pk::ERR, vertices.len() > 3);
    }
}

fn mask(tree: &mut UiTree, state: &EditorState, body: UiNodeId, prefix: &str, mask: &SortingLayerMask2D) {
    note(tree, body, &format!("{prefix}Layers"), "Target Sorting Layers", pk::IC_CANVAS);
    let bits = mask.bits();
    let actions = kit::row(tree, format!("{prefix}LayerPresets"), FIELD_H, 4.0, [0.0; 2]);
    tree.add_child(body, actions);
    button(tree, state, actions, &format!("Btn_{prefix}LayersAll"), "All", bits == 31, pk::PINK, true);
    button(tree, state, actions, &format!("Btn_{prefix}LayersNone"), "None", bits == 0, pk::PINK, true);
    if inspector_available_width(tree, body) < 230.0 {
        dropdown(tree, state, body, &format!("Drop_{prefix}Layers"), &format!("Layers ({} / 5 Selected)", bits.count_ones()));
    } else {
        for (i, (layer, rank)) in SORTING_LAYERS_2D.iter().enumerate() {
            let id = format!("Chk_{prefix}Layer_Inline_{i}");
            let checked = bits & (1 << i) != 0;
            let row = kit::text_btn(tree, state, &id, Some(if checked { ic::CHECK } else { ic::SQUARE }), layer, false, kit::ROW_H, false, checked, if checked { pk::HI } else { pk::TEXT });
            if checked {
                let icon = tree.get(row).unwrap().children[0];
                tree.get_mut(icon).unwrap().style.text_color = pk::PINK;
            }
            let fill_color = if state.hovered == id { crate::inspector_style::HEADER_HOVER } else if checked { SELECTED } else { pk::ZEBRA };
            tree.set_style(row, UiStyle { width: None, corner_radius: 2.0, fill_color, ..tree.get(row).unwrap().style });
            let label = kit::text(tree, format!("{id}::rank"), &format!("{rank:+}"), 10.5, if checked { pk::TEXT } else { pk::MUTED }, FontKind::Mono, None);
            tree.add_child(row, label);
            tree.add_child(body, row);
        }
    }
    let unknown = mask.unknown_layers();
    if !unknown.is_empty() {
        let card = card(tree, body, &format!("{prefix}UnknownMask"), pk::WARN);
        note(tree, card, &format!("{prefix}UnknownText"), &format!("Unknown sorting layers ignored (0 bit): {}", unknown.join(", ")), pk::WARN);
        button(tree, state, card, &format!("Btn_{prefix}CleanLayers"), "Remove Unknown Layer Names", false, pk::IC_CANVAS, true);
    }
}

fn section(tree: &mut UiTree, parent: UiNodeId, id: &str) -> UiNodeId {
    let body = section_body(tree, id);
    tree.add_child(parent, body);
    crate::insp_widgets::compact_inspector_section(tree, body, inspector_available_width(tree, body));
    body
}

pub(crate) fn property(tree: &mut UiTree, body: UiNodeId, id: &str, label: &str) -> UiNodeId {
    if inspector_available_width(tree, body) >= 260.0 { return prop_row(tree, body, id, label); }
    note(tree, body, &format!("{id}::caption"), label, pk::TEXT);
    let row = kit::row(tree, id, FIELD_H, 5.0, [0.0; 2]);
    tree.add_child(body, row);
    row
}

fn pair(tree: &mut UiTree, state: &EditorState, body: UiNodeId, ids: [&str; 2], label: &str, values: [f32; 2]) {
    let row = property(tree, body, ids[0], label);
    for (id, value) in ids.into_iter().zip(values) { input(tree, state, row, id, &fmt_num(value)); }
}

fn fixed_input(tree: &mut UiTree, state: &EditorState, row: UiNodeId, field: &str, value: f32) {
    fixed_input_named(tree, state, row, field, &format!("Input_{field}"), value);
}

pub(crate) fn fixed_input_named(tree: &mut UiTree, state: &EditorState, row: UiNodeId, field: &str, id: &str, value: f32) {
    let slot = kit::fixed(tree, format!("{field}::input_slot"), 52.0, FIELD_H);
    tree.set_style(slot, UiStyle { direction: me_ui::FlexDir::Row, flex_shrink: 0.0, ..tree.get(slot).unwrap().style });
    input_named(tree, state, slot, field, id, &fmt_num(value));
    tree.add_child(row, slot);
}

pub(crate) fn input(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, field: &str, value: &str) {
    input_named(tree, state, parent, field, &format!("Input_{field}"), value);
}

fn input_named(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, field: &str, id: &str, value: &str) {
    let focused = state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field);
    let box_id = field_box(tree, id, state.hovered == id);
    tree.set_style(box_id, UiStyle { width: Some(0.0), border_color: if focused { pk::PINK } else { pk::INPUT_BORDER }, ..tree.get(box_id).unwrap().style });
    let text = if focused {
        tree.spawn(format!("{id}::draft"), WidgetKind::TextInput {
            value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone(),
        }, UiStyle { flex_grow: 1.0, height: Some(FIELD_H), font_size: 11.5, text_color: pk::HI, ..Default::default() })
    } else { kit::text_grow(tree, format!("{id}::value"), value, 11.5, pk::HI, FontKind::Mono) };
    tree.add_child(box_id, text);
    tree.add_child(parent, box_id);
}

fn dropdown(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, value: &str) {
    let menu = picker_field(tree, state, id, None, value, state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id));
    if tree.get(row).is_some_and(|node| node.style.direction == me_ui::FlexDir::Column) {
        let style = tree.get(menu).unwrap().style;
        tree.set_style(menu, UiStyle { width: None, flex_grow: 0.0, flex_shrink: 0.0, ..style });
    }
    tree.add_child(row, menu);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, active: bool, color: [f32; 4], enabled: bool) {
    let segment = id.starts_with("Seg_");
    let color = if segment { pk::TEXT } else { color };
    let text = if !enabled { pk::DIM } else if active && color == pk::PINK { pk::HI } else { color };
    let button = kit::text_btn(tree, state, id, None, label, false, FIELD_H, false, active, text);
    let style = tree.get(button).unwrap().style;
    let column = tree.get(parent).is_some_and(|node| node.style.direction == me_ui::FlexDir::Column);
    let highlight = if color == pk::IC_LIGHT { [0.231, 0.188, 0.086, 1.0] } else if color == pk::IC_CANVAS { [0.110, 0.192, 0.290, 1.0] } else { SELECTED };
    tree.set_style(button, UiStyle { width: if column { None } else { style.width }, flex_grow: if column { 0.0 } else { 1.0 }, flex_shrink: 1.0,
        fill_color: if segment { crate::theme_ext::hex(if active { 0x535353 } else { 0x303030 }) } else if active { highlight } else { style.fill_color },
        border_color: if segment { crate::inspector_style::EDGE } else if active { color } else { style.border_color },
        border_width: if segment || active { 1.0 } else { style.border_width }, corner_radius: 2.0, ..style });
    if column && inspector_available_width(tree, parent) < 230.0 && label.len() > 21 {
        let child = tree.get(button).unwrap().children[0];
        if let Some(node) = tree.get_mut(child) && let WidgetKind::Label { font_size, .. } = &mut node.kind { *font_size = 10.5; }
    }
    tree.add_child(parent, button);
}

pub(crate) fn note(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4]) {
    let in_row = tree.get(parent).is_some_and(|node| node.style.direction == me_ui::FlexDir::Row);
    let width = (inspector_available_width(tree, parent) - 38.0).max(100.0);
    let label = if in_row { kit::text(tree, id, value, 10.5, color, FontKind::Sans, None) } else {
        let lines = wrap_lines(value, width);
        let group = tree.spawn(id, WidgetKind::Panel, UiStyle { flex_shrink: 0.0, ..Default::default() });
        for (i, line) in lines.iter().enumerate() {
            let label = kit::text(tree, format!("{id}::line_{i}"), line, 10.5, color, FontKind::Sans, None);
            tree.add_child(group, label);
        }
        group
    };
    tree.add_child(parent, label);
}

fn wrap_lines(value: &str, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in value.split_whitespace() {
        if kit::measure(word, 10.5, FontKind::Sans) > width {
            if !lines.last().unwrap().is_empty() { lines.push(String::new()); }
            for ch in word.chars() {
                let line = lines.last_mut().unwrap();
                line.push(ch);
                if kit::measure(line, 10.5, FontKind::Sans) > width && line.chars().count() > 1 {
                    line.pop();
                    lines.push(ch.to_string());
                }
            }
            continue;
        }
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && kit::measure(line, 10.5, FontKind::Sans) + kit::measure(word, 10.5, FontKind::Sans) + 5.0 > width {
            lines.push(word.into());
        } else {
            if !line.is_empty() { line.push(' '); }
            line.push_str(word);
        }
    }
    lines
}

pub(crate) fn card(tree: &mut UiTree, parent: UiNodeId, id: &str, color: [f32; 4]) -> UiNodeId {
    let fill_color = if color == pk::ERR { [0.212, 0.114, 0.133, 1.0] } else if color == pk::WARN { [0.2, 0.153, 0.094, 1.0] } else { [0.106, 0.165, 0.231, 1.0] };
    let card = tree.spawn(id, WidgetKind::Panel, UiStyle { pad: Some([6.0, 5.0, 6.0, 5.0]), gap: 3.0, flex_shrink: 0.0, corner_radius: 4.0, border_width: 1.0, border_color: color, fill_color, ..Default::default() });
    tree.add_child(parent, card);
    card
}

pub(crate) fn slider(tree: &mut UiTree, row: UiNodeId, id: &str, fraction: f32, color: [f32; 4], enabled: bool) {
    let hit = tree.spawn(id, WidgetKind::Panel, UiStyle { flex_grow: 2.0, width: Some(0.0), height: Some(FIELD_H), justify: Some(Align::Center), corner_radius: 0.0, ..Default::default() });
    crate::inspector_style::slider_parts(tree, hit, id, fraction, color, enabled);
    tree.add_child(row, hit);
}

fn curve(tree: &mut UiTree, body: UiNodeId, light: &Light2D) {
    let plot = kit::row(tree, "Light2dFalloffCurve", 36.0, 0.0, [0.0; 2]);
    tree.set_style(plot, UiStyle { align_items: Some(Align::End), fill_color: pk::INPUT, corner_radius: 0.0, ..tree.get(plot).unwrap().style });
    let core = (light.inner_radius / light.outer_radius.max(1e-5)).clamp(0.0, 1.0);
    for i in 0..32 {
        let x = i as f32 / 31.0;
        let u = ((x - core) / (1.0 - core).max(1e-5)).clamp(0.0, 1.0);
        let height = (1.0 - u * u * (3.0 - 2.0 * u)).powf(light.falloff_exponent.clamp(0.1, 16.0)) * 32.0;
        let bar = tree.spawn(format!("Light2dFalloffCurve::bar{i}"), WidgetKind::Panel, UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some((height + 1.0).max(1.0)), corner_radius: 0.0, fill_color: [0.91, 0.77, 0.28, 0.8], ..Default::default() });
        tree.add_child(plot, bar);
    }
    tree.add_child(body, plot);
}
