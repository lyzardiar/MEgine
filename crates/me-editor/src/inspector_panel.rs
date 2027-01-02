//! Unity-aligned `Inspector` dockable panel:
//! - Entity Header: `[x] Active`, editable Name input, `[ ] Static`, `Tag v`, `Layer v`
//! - `Transform` + `⋮` Component Context Menu
//! - 3-part `Mesh Filter` + `Mesh Renderer` + `Material` via `mesh_inspector`
//! - `DirectionalLight`, `PointLight`, `Camera`, plus Physics/Audio/Timeline via `inspector_components`
//! - Asset Inspector (including `Model Importer` 3D preview for `.glb`/`.gltf` models)
//! - Interactive Dual-Mode 3D `PREVIEW [Mesh | Material]` drawer at the bottom.

#[path = "inspector_trail_2d.rs"]
pub(crate) mod trail;
#[path = "inspector_line_renderer_2d.rs"]
pub(crate) mod line_renderer_2d;
mod directional_shadow;
pub(crate) mod data_asset;
pub(crate) mod point_shadow;
#[path = "tile_inspector_actions.rs"]
pub(crate) mod tile_inspector_actions;
#[path = "tile_inspector_ui.rs"]
pub(crate) mod tile_inspector_ui;

#[path = "inspector_script.rs"]
pub(crate) mod script;
#[cfg(test)]
#[path = "inspector_script_checks.rs"]
mod script_checks;
#[cfg(test)]
#[path = "inspector_shared_controls_tests.rs"]
mod inspector_shared_controls_tests;
#[cfg(test)]
mod play_notice_tests;
#[path = "inspector_script_input.rs"]
pub(crate) mod script_input;
#[path = "inspector_script_console.rs"]
pub(crate) mod script_console;
#[path = "inspector_script_assets.rs"]
pub(crate) mod script_assets;
#[path = "inspector_script_data.rs"]
mod script_data;
#[path = "inspector_script_actions.rs"]
pub(crate) mod script_actions;
#[path = "script_ui_state.rs"]
pub(crate) mod script_ui;

use crate::insp_widgets::{
    checkbox_value, checkbox_row, color_swatch_btn, component_header, field_box,
    picker_field, prop_row, section_body, inspector_slider, FIELD_H,
};
use crate::inspector_components::{build_asset_inspector, build_extended_components};
use crate::kit;
use crate::mesh_inspector::{
    PreviewDrawerLayout, attach_dual_preview_drawer, build_unity_mesh_sections, resolve_mesh_meta,
};
use crate::inspector_actions::{header, transforms};
use crate::state::{layer_name, EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
#[path = "inspector_multi.rs"]
mod multi;
#[path = "inspector_prefab.rs"]
pub(crate) mod prefab;
#[path = "inspector_prefab_nested_asset.rs"]
pub(crate) mod nested_asset;
#[path = "inspector_asset_lock.rs"]
pub(crate) mod asset_lock;

use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

fn light_type(tree: &mut UiTree, state: &EditorState, sec: UiNodeId, id: &str, value: &str, kind: crate::state::CompKind) {
    let row = crate::insp_widgets::property_rows(tree, sec, &format!("{id}Row"), "Type", 90.0, 4.0).1;
    let picker = picker_field(tree, state, id, None, value, state.open_menu == OpenMenu::LightTypePick && state.context_comp == Some(kind));
    tree.add_child(row, picker);
}

pub fn build_inspector(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    build_inspector_for_tab(tree, app, state, "inspector", w, h)
}

fn has_asset_editor(state: &EditorState, tab_id: &str, effective_locked: bool) -> bool {
    let is_primary = tab_id == "inspector";
    state.audio.deferred.is_some()
        || (!is_primary && effective_locked && state.inspector_pro.secondary_locked_asset_path(tab_id).is_some())
        || (is_primary && state.inspector_locked && state.locked_asset.is_some())
        || crate::asset_db::material_inspector::path(state).is_some()
        || crate::state::input_actions_editor::inspector_selected(state)
        || (state.code.debugger.paused.is_none() && crate::inspector_skin2d::swap::asset_selected(state))
        || (state.code.debugger.paused.is_none() && crate::inspector_skin2d::selected(state))
        || (state.code.debugger.paused.is_none() && crate::inspector_panel::tile_inspector_actions::is_selected(state))
        || (state.code.debugger.paused.is_none() && crate::rule_tile_actions::is_selected(state))
        || crate::rule_tile_variant::is_selected(state)
        || prefab::variant_asset::selected(state).is_some()
        || asset_lock::selected_preview(state).is_some()
}

fn disable_secondary_controls(tree: &mut UiTree, content: UiNodeId, start: usize) {
    let Some(children) = tree.get(content).map(|n| n.children[start.min(n.children.len())..].to_vec()) else {
        return;
    };
    let mut stack = children;
    while let Some(id) = stack.pop() {
        let Some(node) = tree.get(id) else { continue };
        let keep_interactive = node.name.starts_with("Fold_")
            || node.name == "InspTransformSpaceBtn"
            || matches!(
                node.name.as_str(),
                "Virtual2D_Fold" | "Line2DFold" | "Particle2DFoldComponent" | "Particle3DFoldComponent"
            );
        let child_ids = node.children.clone();
        if !keep_interactive
            && matches!(
                node.kind,
                WidgetKind::Button { .. }
                    | WidgetKind::Toggle { .. }
                    | WidgetKind::TextInput { .. }
                    | WidgetKind::Slider { .. }
            )
            && let Some(n) = tree.get_mut(id)
        {
            n.kind = WidgetKind::Panel;
        }
        stack.extend(child_ids);
    }
}

pub fn build_inspector_for_tab(tree: &mut UiTree, app: &App, state: &EditorState, tab_id: &str, w: f32, h: f32) -> UiNodeId {
    let is_primary = tab_id == "inspector";
    let (targets_slice, effective_locked, effective_scroll, locked_asset_path) = if is_primary {
        let scroll = state.prefab_ui.reveal_scroll.get().or(state.script_ui.reveal_scroll.get()).unwrap_or(state.insp_scroll);
        (
            state.inspected_entities().to_vec(),
            state.inspector_locked,
            scroll,
            state.locked_asset.as_ref().map(|a| a.path.clone()),
        )
    } else if let Some((locked, entities, asset_path, scroll)) = state.inspector_pro.with_secondary(tab_id, |t| {
        (t.locked, t.locked_entities.clone(), t.locked_asset_path.clone(), t.scroll)
    }) {
        let targets = if locked && asset_path.is_none() {
            entities
        } else if locked {
            Vec::new()
        } else {
            state.inspected_entities().to_vec()
        };
        (targets, locked, scroll, asset_path)
    } else {
        (state.inspected_entities().to_vec(), false, 0.0, None)
    };
    let effective_debug = state.inspector_pro.debug_mode_for(tab_id);
    let effective_query = state.inspector_pro.search_query_for(tab_id);
    let asset_active = has_asset_editor(state, tab_id, effective_locked);
    let selected_asset = if !is_primary && effective_locked {
        locked_asset_path.clone()
    } else {
        asset_lock::selected_preview(state).map(std::path::Path::to_path_buf)
    };
    let read_only_secondary = !is_primary && effective_locked && targets_slice.as_slice() != state.inspected_entities();
    let cache_view = crate::inspector_pro::cache::TabCacheView {
        tab_id,
        targets: &targets_slice,
        selected_asset,
        locked_asset: locked_asset_path,
        inspector_locked: effective_locked,
        read_only_secondary,
        scroll: effective_scroll,
        debug_mode: effective_debug,
        search_query: &effective_query,
    };
    if !asset_active
        && let Some(cached) = crate::inspector_pro::cache::try_splice_cached(tree, app, state, &cache_view, w, h)
    {
        return cached;
    }
    if is_primary {
        crate::inspector_pro::cache::invalidate_last_slot();
        if !asset_lock::selected_preview(state).is_some_and(crate::timeline_2d_actions::is_clip) {
            state.asset_preview.clip.take();
        }
        state.inspector_folds.clear_layout();
        state.inspector_order.clear_layout();
        state.render_target_layers_inspector.begin_layout();
        state.texture_inspector.begin_layout();
        state.script_ui.focus_order.borrow_mut().clear();
        crate::inspector_camera_follow_2d::clear_layout(state);
        crate::inspector_camera_stack_2d::clear_layout(state);
        state.lod_inspector.clear_layout();
        state.audio.focus_order.borrow_mut().clear();
    }
    let show_asset_bar = asset_active && w >= 210.0 && h >= 180.0;
    let resolved_bar_asset = show_asset_bar
        .then(|| crate::inspector_pro::ping::resolve_inspected_asset_path(state, tab_id, effective_locked))
        .flatten();
    let inner_h = if resolved_bar_asset.is_some() { h - crate::inspector_pro::ping::ASSET_LOCATE_BAR_H } else { h };
    let (root, is_asset_early_return) = build_inspector_uncached(tree, app, state, tab_id, &targets_slice, effective_locked, effective_scroll, effective_debug, &effective_query, w, inner_h);
    if !asset_active && !is_asset_early_return {
        crate::inspector_pro::cache::store_built_subtree(tree, root, app, state, &cache_view, w, h);
    }
    if is_asset_early_return
        && let Some(asset_path) = resolved_bar_asset
    {
        return crate::inspector_pro::ping::wrap_asset_locate_bar(tree, state, root, &asset_path, tab_id, w, h);
    }
    root
}

#[allow(clippy::too_many_arguments)]
fn build_inspector_uncached(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    tab_id: &str,
    tab_targets: &[me_ecs::Entity],
    effective_locked: bool,
    effective_scroll: f32,
    effective_debug: bool,
    effective_query: &str,
    w: f32,
    h: f32,
) -> (UiNodeId, bool) {
    let is_primary = tab_id == "inspector";
    if state.audio.deferred.is_some() && let Some(draft) = &state.audio.draft {
        return (crate::state::audio::importer_ui::build(tree, app, state, &draft.path, w, h), true);
    }
    if !is_primary && effective_locked && let Some(path) = state.inspector_pro.secondary_locked_asset_path(tab_id) {
        return (build_asset_inspector(tree, state, &path, w, h), true);
    }
    if is_primary && state.inspector_locked && let Some(asset) = &state.locked_asset {
        return (asset_lock::build(tree, state, asset, w, h), true);
    }
    if let Some(path) = crate::asset_db::material_inspector::path(state) {
        return (crate::asset_db::material_inspector::build(tree, app, state, path, w, h), true);
    }
    if crate::state::input_actions_editor::inspector_selected(state) {
        use crate::state::input_actions_editor::{Surface, build};
        return (build(tree, app, state, Surface::Inspector, w, h), true);
    }
    if state.code.debugger.paused.is_none() && crate::inspector_skin2d::swap::asset_selected(state) && let Some(path) = &state.selected_asset
        && let Some(body) = crate::inspector_skin2d::swap::asset(tree, state, path, w, h) { return (body, true); }
    if state.code.debugger.paused.is_none() && crate::inspector_skin2d::selected(state) && let Some(path) = &state.selected_asset {
        return (crate::inspector_skin2d::asset(tree, state, path, w, h), true);
    }
    if state.code.debugger.paused.is_none() && crate::inspector_panel::tile_inspector_actions::is_selected(state) && let Some(path) = &state.selected_asset {
        return (crate::inspector_panel::tile_inspector_ui::build(tree, state, path, w, h), true);
    }
    if state.code.debugger.paused.is_none() && crate::rule_tile_actions::is_selected(state) && let Some(path) = &state.selected_asset {
        return (crate::rule_tile_ui::build(tree, state, path, w, h), true);
    }
    if crate::rule_tile_variant::is_selected(state) && let Some(path) = &state.selected_asset {
        return (crate::rule_tile_variant::ui::build(tree, state, path, w, h), true);
    }
    if let Some(path) = prefab::variant_asset::selected(state)
        && let Some(panel) = prefab::variant_asset::build(tree, state, path, w, h)
    {
        return (panel, true);
    }
    if let Some(panel) = nested_asset::build(tree, state, w, h) { return (panel, true); }
    if let Some(asset_path) = asset_lock::selected_preview(state) {
        if data_asset::is_asset(state, asset_path) {
            return (data_asset::build(tree, state, asset_path, w, h), true);
        }
        if me_asset::physics_material_2d::is_material_path(asset_path) {
            return (crate::physics_material_2d::asset::build(tree, app, state, asset_path, w, h), true);
        }
        if crate::state::audio::is_audio(asset_path) || crate::state::audio::unsupported(asset_path) {
            return (crate::state::audio::importer_ui::build(tree, app, state, asset_path, w, h), true);
        }
        if crate::timeline_2d_actions::is_clip(asset_path) {
            return (crate::inspector_anim2d::asset(tree, state, asset_path, w, h), true);
        }
        if crate::canvas_ops::image_asset(asset_path) {
            if let Some(panel) = crate::texture_inspector::build(tree, app, state, asset_path, w, h) { return (panel, true); }
            return (crate::sprite_importer::build(tree, state, asset_path, w, h), true);
        }
        if crate::render_texture_actions::is_asset(asset_path) { return (crate::render_texture_ui::build_asset(tree, app, state, asset_path, w, h), true); }
        if crate::sprite_atlas_ui::is_atlas(asset_path) {
            return (crate::sprite_atlas_ui::build(tree, state, asset_path, w, h), true);
        }
        if crate::font_importer::recognizes(asset_path) { return (crate::font_importer::build(tree, app, state, asset_path, w, h), true); }
        if crate::localization_actions::is_table(asset_path) { return (crate::localization_table_ui::build(tree, app, state, asset_path, w, h), true); }
        if crate::asset_db::typed_material::is_asset(asset_path) {
            return (crate::asset_db::typed_material::build(tree, app, state, asset_path, w, h), true);
        }
        if crate::surface_preview::supports(asset_path) {
            return (crate::surface_preview::build(tree, state, asset_path, w, h), true);
        }
        return (build_asset_inspector(tree, state, asset_path, w, h), true);
    }

    let targets = tab_targets;
    let multiple = targets.len() > 1;
    let sel = if multiple {
        targets.first().copied().filter(|e| app.world.get_entity(*e).is_ok())
    } else if is_primary {
        state.inspected_entity().filter(|e| app.world.get_entity(*e).is_ok())
    } else {
        targets.first().copied().filter(|e| app.world.get_entity(*e).is_ok())
    };
    let read_only_secondary = !is_primary && effective_locked && targets != state.inspected_entities();
    let locked = read_only_secondary || targets.iter().any(|e| state.locked_entities.contains(&e.to_bits()));
    let mesh_comp = sel.filter(|_| !multiple).and_then(|e| app.world.get::<MeshRenderer>(e).copied());
    let scroll_max = crate::panels::inspector_scroll::current_scroll_max(state, tab_id);
    let content_w = crate::panels::inspector_scroll::content_width(w, scroll_max);
    let label_ratio = state.inspector_pro.effective_label_ratio();
    let outer = tree.spawn(
        crate::panels::inspector_scroll::outer_name(tab_id),
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: crate::inspector_style::SURFACE, flex_shrink: 0.0, ..Default::default() },
    );

    let lock_h = crate::script_debug_ui::inspector_lock(tree, outer, state, w);
    let mut room = h - lock_h;
    if sel.is_some() && state.is_playing && state.code.debugger.paused.is_none() {
        let preview_header = mesh_comp.map_or(0.0, |_| PreviewDrawerLayout::new(state, w, 0.0, false).height());
        room -= play_notice(tree, outer, state, w, room - preview_header);
    }
    let show_toolbar = sel.is_some() && room >= 180.0 && w >= 240.0;
    if show_toolbar {
        let summary = if effective_query.is_empty() {
            None
        } else if is_primary {
            state.inspector_pro.search_match_count.get()
        } else {
            state.inspector_pro.secondary_search_match_count(tab_id)
        };
        let focused = state.focused_input == FocusedInput::InspectorSearch
            && (state.inspector_pro.active_tab == tab_id || (is_primary && state.inspector_pro.active_tab.is_empty()));
        crate::inspector_pro::toolbar::build_filter_bar(tree, state, outer, tab_id, effective_query, focused, summary, w);
        room -= crate::inspector_pro::toolbar::TOOLBAR_H;
    }
    let preview = mesh_comp.map(|_| PreviewDrawerLayout::new(state, w, room - 80.0, false));
    let scroll_h = (room - preview.map_or(0.0, PreviewDrawerLayout::height)).max(1.0);
    let body = tree.spawn(
        crate::panels::inspector_scroll::body_name(tab_id),
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(content_w), height: Some(scroll_h), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let Some(e) = sel else {
        let pad = kit::fixed(tree, "InspEmpty::pad", 1.0, ((room - 44.0) * 0.4).max(0.0));
        tree.add_child(body, pad);
        for (id, s, c) in [("InspEmpty::t", "No selection", pk::HI), ("InspEmpty::s", "Select a GameObject or Asset", pk::MUTED)] {
            let t = tree.spawn(
                id,
                WidgetKind::Label { text: s.into(), font_size: 12.5 },
                UiStyle { height: Some(22.0), text_color: c, text_align: TextAlign::Center, ellipsis: true, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(body, t);
        }
        tree.add_child(outer, body);
        return (outer, false);
    };

    let content = tree.spawn(
        crate::panels::inspector_scroll::content_name(tab_id),
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 0.0, corner_radius: 0.0, absolute_pos: Some([0.0, -effective_scroll.max(0.0)]), width: Some(content_w), ..Default::default() },
    );
    if effective_debug {
        crate::inspector_pro::debug_view::build_debug_inspector_filtered(tree, app, state, content, e, content_w, effective_query);
        tree.add_child(body, content);
        crate::panels::inspector_scroll::attach(tree, state, outer, body, tab_id, w, scroll_h, effective_scroll, scroll_max);
        return (outer, false);
    }
    if !multiple {
        prefab::build_banner(tree, app, state, content, e, content_w);
        crate::inspector_virtual_list::banner(tree, app, state, content, e, content_w);
    }

    // Unity Header Row 1: [x] Active | Icon | Editable Name | [ ] Static
    let name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
    let active = header::common_for(targets, app, header::active);
    let static_mask = crate::inspector_pro::actions::common_static_flags_for(targets, app);
    let is_static = match static_mask {
        Some(m) if m == me_scene::SceneStaticFlags::EVERYTHING => Some(true),
        Some(0) => Some(false),
        _ => None,
    };
    let start = tree.get(content).unwrap().children.len();
    let hdr = kit::row(tree, "InspNameRow", 34.0, 3.0, [8.0, 10.0]);
    tree.get_mut(hdr).unwrap().style.fill_color = crate::inspector_style::HEADER;
    let act_cb = checkbox_value(tree, "InspActiveToggle", active, !locked);
    tree.get_mut(act_cb).unwrap().accessible_label = Some("Active".into());
    tree.add_child(hdr, act_cb);
    if !multiple { prefab::decorate_header_field(tree, app, state, e, w, "active"); }
    let (glyph, color) = if multiple { (ic::LAYERS, pk::IC_NODE) } else { node_icon(app, e) };
    let i = kit::icon(tree, "InspNameRow::ic", glyph, 14.0, color);
    tree.add_child(hdr, i);
    if multiple {
        let label = if w < 260.0 { format!("{} selected", targets.len()) } else { format!("{} GameObjects", targets.len()) };
        let count = kit::text_grow(tree, "InspSelectionCount", &label, 12.0, pk::HI, FontKind::SansSemibold);
        tree.add_child(hdr, count);
    } else if !read_only_secondary && state.focused_input == FocusedInput::InspectorName && state.name_edit.inspector_target.is_none_or(|target| target == e) {
        let inp = crate::name_edit::field(tree, state, crate::name_edit::INSPECTOR, "Name", w - 106.0, UiStyle {
            flex_grow: 1.0, width: Some(0.0), height: Some(FIELD_H), corner_radius: 2.0, border_width: 1.0,
            border_color: pk::PINK, fill_color: crate::inspector_style::INPUT,
            pad: Some([5.0, 0.0, 4.0, 0.0]), ..Default::default()
        });
        tree.add_child(hdr, inp);
    } else {
        let field = field_box(tree, "InspEntityName", !read_only_secondary && state.hovered == "InspEntityName");
        if read_only_secondary {
            tree.get_mut(field).unwrap().kind = WidgetKind::Panel;
        }
        tree.get_mut(field).unwrap().accessible_label = Some(name.clone());
        let t = kit::text_grow(tree, "InspEntityName::lbl", &name, 12.5, pk::HI, FontKind::SansSemibold);
        tree.add_child(field, t);
        tree.add_child(hdr, field);
    }
    if !multiple { prefab::decorate_header_field(tree, app, state, e, w, "name"); }
    let st_cb = checkbox_value(tree, "InspStaticToggle", is_static, !locked);
    tree.get_mut(st_cb).unwrap().accessible_label = Some("Static".into());
    tree.add_child(hdr, st_cb);
    let st_lbl = kit::text(tree, "InspStaticToggle::lbl", "Static", 11.5, if locked { pk::MUTED } else { pk::TEXT }, FontKind::Sans, None);
    tree.add_child(hdr, st_lbl);
    if w >= 210.0 && !locked {
        let sf_open = state.open_menu == OpenMenu::StaticFlagsPick;
        let sf_color = if sf_open { pk::ACCENT } else { pk::MUTED };
        let sf_btn = kit::icon_btn(tree, state, "InspStaticFlagsBtn", ic::CHEVRON_DOWN, 22.0, 11.5, sf_open, sf_color);
        if sf_open && let Some(node) = tree.get_mut(sf_btn) {
            node.style.border_width = 1.0;
            node.style.border_color = pk::ACCENT;
            node.style.fill_color = crate::theme_ext::with_alpha(pk::ACCENT_FILL, 0.35);
        }
        tree.set_tooltip(sf_btn, "Static Editor Flags");
        tree.add_child(hdr, sf_btn);
    }
    tree.add_child(content, hdr);

    // Unity Header Row 2: Tag dropdown | Layer dropdown
    let tag_str = header::common_for(targets, app, header::tag).unwrap_or(transforms::MIXED);
    let layer = header::common_for(targets, app, header::layer);
    let physics_3d = !multiple && crate::inspector_components::physics_3d::has_physics(&app.world, e);
    let physics = targets.iter().any(|&t| crate::inspector_components::physics_3d::has_physics(&app.world, t) || crate::physics_2d::has_physics(&app.world, t));
    let layer_str = match layer {
        Some(layer) if let Some(name) = state.tag_layers.layer(state, layer) => format!("{name} ({layer})"),
        Some(layer) if !physics_3d && !physics && !crate::state::UNITY_LAYERS.iter().any(|&(id, _)| id == layer) => format!("Layer {layer}"),
        Some(layer) if physics_3d => crate::inspector_components::physics_3d::layer_label(layer),
        Some(layer) if physics => crate::physics_2d::layer_label(layer),
        Some(layer) => layer_name(layer).into(),
        None => transforms::MIXED.into(),
    };
    let meta = kit::row(tree, "InspTagLayerRow", 30.0, 6.0, [10.0, 10.0]);
    tree.get_mut(meta).unwrap().style.fill_color = crate::inspector_style::HEADER;
    let tl = kit::text(tree, "InspTag::l", "Tag", 11.5, pk::TEXT, FontKind::Sans, None);
    let tf = picker_field(tree, state, "InspTagPick", None, tag_str, state.open_menu == OpenMenu::TagPick);
    let ll = kit::text(tree, "InspLayer::l", "Layer", 11.5, pk::TEXT, FontKind::Sans, None);
    let layer_id = if physics_3d { "InspLayerBtn" } else if physics && state.is_playing { "InspLayerPick::readonly" } else { "InspLayerPick" };
    let lf = picker_field(tree, state, layer_id, None, &layer_str, matches!(state.open_menu, OpenMenu::LayerPick | OpenMenu::PhysicsLayers | OpenMenu::Physics3dLayers));
    if locked { crate::inspector_components::physics_3d::make_readonly(tree, tf); }
    if locked || physics && state.is_playing { crate::inspector_components::physics_3d::make_readonly(tree, lf); }
    if physics_3d && layer.is_some_and(|l| l > 31) { tree.set_style(lf, UiStyle { border_color: pk::ERR, ..tree.get(lf).unwrap().style }); }
    tree.add_child(meta, tl);
    tree.add_child(meta, tf);
    tree.add_child(content, meta);
    let layer_row = if w < 260.0 {
        let row = kit::row(tree, "InspPhysicsLayerRow", 28.0, 6.0, [10.0, 10.0]);
        tree.get_mut(row).unwrap().style.fill_color = crate::inspector_style::HEADER;
        tree.add_child(content, row);
        row
    } else { meta };
    tree.add_child(layer_row, ll);
    tree.add_child(layer_row, lf);
    if meta != layer_row {
        for id in [tl, ll] { tree.set_style(id, UiStyle { width: Some(42.0), ..tree.get(id).unwrap().style }); }
    }

    // Transform component (with Unity `⋮` kebab menu!)
    if read_only_secondary {
        crate::insp_widgets::property_message(tree, content, "InspSelectionLocked", "Locked Secondary Inspector (read-only)", pk::MUTED);
    } else if locked {
        crate::insp_widgets::property_message(tree, content, "InspSelectionLocked", "Locked in Hierarchy", pk::MUTED);
    }
    let sections_start = tree.get(content).unwrap().children.len();
    if targets.iter().all(|&t| transforms::visible(state, app, t)) {
        let open = !state.fold_transform;
        component_header(
            tree,
            state,
            content,
            "Fold_Transform",
            Some((ic::MOVE, pk::IC_NODE)),
            "Transform",
            open,
            Some(("CompMenu_Transform", ic::MORE_VERTICAL)),
        );
        if let Some(&hdr_id) = tree.get(content).and_then(|n| n.children.last()) {
            let ws = state.inspector_pro.transform_world_space;
            let sp_lbl = if ws { "World" } else { "Local" };
            let sp_btn = kit::text_btn(tree, state, "InspTransformSpaceBtn", None, sp_lbl, false, 18.0, true, ws, if ws { pk::HI } else { pk::MUTED });
            tree.set_tooltip(sp_btn, "Switch Transform Readout Between Local and World Space");
            tree.add_child(hdr_id, sp_btn);
            if let Some(mut order) = tree.get(hdr_id).map(|n| n.children.clone())
                && order.len() >= 2
            {
                let insert_at = order.len() - 2;
                let last = order.pop().unwrap();
                order.insert(insert_at, last);
                tree.reorder_children(hdr_id, &order);
            }
        }
        if open && let Some([position, rotation, scale]) = transforms::common_in_space_for(targets, app, state.inspector_pro.transform_world_space) {
            let sec = section_body(tree, "InspTransformBody");
            tree.add_child(content, sec);
            vec3_row(tree, state, sec, "Pos", "Position", position, locked);
            vec3_row(tree, state, sec, "Rot", "Rotation", rotation, locked);
            vec3_row(tree, state, sec, "Scale", "Scale", scale, locked);
        }
    }

    if multiple {
        multi::build(tree, app, state, content, content_w);
        crate::inspector_style::sections_with_ratio(tree, content, start, label_ratio);
        if is_primary {
            state.inspector_folds.publish(tree, content, targets);
        }
        add_button(tree, state, content, content_w);
        if read_only_secondary {
            disable_secondary_controls(tree, content, sections_start);
        }
        tree.add_child(body, content);
        attach_label_split_strips(tree, state, content, tab_id, content_w, label_ratio);
        crate::panels::inspector_scroll::attach(tree, state, outer, body, tab_id, w, scroll_h, effective_scroll, scroll_max);
        return (outer, false);
    }

    crate::inspector_sorting_group::build(tree, app, state, content, e, w);

    // 3-Part Unity Mesh Filter + Mesh Renderer + Material foldouts
    if let Some(ref mr) = mesh_comp {
        build_unity_mesh_sections(tree, app, state, content, e, mr);
    } else {
        crate::inspector_skinned_3d::entity_section(tree, app, state, content, e, w);
    }

    // Keep the sections independent for scenes that already contain several light types.
    if let Some(dl) = app.world.get::<DirectionalLight>(e) {
        let open = !state.fold_directional_light;
        component_header(tree, state, content, "Fold_DirLight", Some((ic::SUN, pk::IC_LIGHT)), "Directional Light", open, Some(("CompMenu_DirLight", ic::MORE_VERTICAL)));
        if open {
            let sec = section_body(tree, "InspDirLightBody");
            tree.add_child(content, sec);
            light_type(tree, state, sec, "DirLightType", "Directional", crate::state::CompKind::DirectionalLight);
            let r = prop_row(tree, sec, "DirLightColorRow", "Color");
            let sw = color_swatch_btn(tree, state, "OpenColor_DirLight", [dl.color[0], dl.color[1], dl.color[2], 1.0]);
            tree.add_child(r, sw);
            inspector_slider(tree, state, sec, "Slider_DirLightIntensity", "Intensity", dl.intensity);
            checkbox_row(tree, sec, "DirLightShadowsToggle", "Cast Shadows", dl.cast_shadows);
            directional_shadow::draw(tree, sec, app, state, e, dl);
        }
    }
    if let Some(pl) = app.world.get::<PointLight>(e) {
        let open = !state.fold_point_light;
        component_header(tree, state, content, "Fold_PointLight", Some((ic::LIGHTBULB, pk::IC_LIGHT)), "Point Light", open, Some(("CompMenu_PointLight", ic::MORE_VERTICAL)));
        if open {
            let sec = section_body(tree, "InspPtLightBody");
            tree.add_child(content, sec);
            light_type(tree, state, sec, "PointLightType", "Point", crate::state::CompKind::PointLight);
            let r = prop_row(tree, sec, "PointLightColorRow", "Color");
            let sw = color_swatch_btn(tree, state, "OpenColor_PointLight", [pl.color[0], pl.color[1], pl.color[2], 1.0]);
            tree.add_child(r, sw);
            inspector_slider(tree, state, sec, "Slider_LightIntensity", "Intensity", pl.intensity);
            inspector_slider(tree, state, sec, "Slider_LightRange", "Range", pl.range);
            point_shadow::draw(tree, sec, app, state, e);
        }
    }

    if let Some(light) = app.world.get::<me_render::SpotLight>(e) {
        let open = !state.fold_light;
        let toggle = crate::insp_widgets::component_header_checkable(tree, state, content, "Fold_SpotLight", "SpotEnabledToggle", light.enabled, Some((ic::LIGHTBULB, pk::IC_LIGHT)), "Spot Light", open, "CompMenu_SpotLight");
        if !crate::inspector_actions::components::edit_lock(state, e).is_empty() { crate::insp_widgets::disable_checkbox(tree, toggle); }
        if open {
            let sec = section_body(tree, "InspSpotLightBody");
            tree.add_child(content, sec);
            light_type(tree, state, sec, "SpotLightType", "Spot", crate::state::CompKind::SpotLight);
            checkbox_row(tree, sec, "SpotShadowsToggle", "Cast Shadows", light.cast_shadows);
            let r = prop_row(tree, sec, "SpotColorRow", "Color");
            let sw = color_swatch_btn(tree, state, "OpenColor_Spot", [light.color[0], light.color[1], light.color[2], 1.0]);
            tree.add_child(r, sw);
            for (id, label, value) in [
                ("Slider_SpotIntensity", "Intensity", light.intensity),
                ("Slider_SpotRange", "Range", light.range),
                ("Slider_SpotInnerAngle", "Inner Angle", light.inner_angle_deg),
                ("Slider_SpotOuterAngle", "Outer Angle", light.outer_angle_deg),
                ("Slider_SpotShadowBias", "Shadow Bias", light.shadow_bias),
                ("Slider_SpotShadowNear", "Shadow Near", light.shadow_near),
            ] { inspector_slider(tree, state, sec, id, label, value); }
        }
    }

    // Camera component
    if let Some(cam) = app.world.get::<Camera3D>(e) {
        let open = !state.fold_camera;
        component_header(tree, state, content, "Fold_Camera", Some((ic::VIDEO, pk::IC_CAMERA)), "Camera", open, Some(("CompMenu_Camera", ic::MORE_VERTICAL)));
        if open {
            let sec = section_body(tree, "InspCamBody");
            tree.add_child(content, sec);
            let active_label = if app.world.get::<me_scene::CameraTargetTexture>(e).is_some() { "Offscreen Active" } else { "Main Active" };
            checkbox_row(tree, sec, "CamActiveToggle", active_label, cam.active);
            crate::render_texture_ui::camera(tree, app, state, sec, e);
            let r = prop_row(tree, sec, "CamClearRow", "Background");
            let sw = color_swatch_btn(tree, state, "OpenColor_Camera", cam.clear_color);
            tree.add_child(r, sw);
            crate::inspector_2d::camera_fields(tree, app, state, sec, cam, e);
            if cam.projection == me_render::CameraProjection::Perspective {
                inspector_slider(tree, state, sec, "Slider_CamFov", "Field of View", cam.fov_y_degrees);
            }
            inspector_slider(tree, state, sec, "Slider_CamNear", "Near Clip", cam.near);
            inspector_slider(tree, state, sec, "Slider_CamFar", "Far Clip", cam.far);
        }
    }

    crate::inspector_camera_stack_2d::build(tree, app, state, content, e, w);
    crate::inspector_virtual_camera_2d::build(tree, app, state, content, e, w);
    crate::inspector_camera_follow_2d::build(tree, app, state, content, e, w);
    crate::inspector_lod_group::build(tree, app, state, content, e, w);
    crate::inspector_anim2d::build(tree, app, state, content, e, w);
    crate::inspector_2d::build(tree, app, state, content, e);
    crate::inspector_lighting_2d::build(tree, app, state, content, e);
    crate::inspector_nav::build(tree, app, state, content, e);
    crate::inspector_ragdoll_3d::build(tree, app, state, content, e);
    crate::inspector_decal::build(tree, app, state, content, e);
    crate::inspector_reflection_probe::build(tree, app, state, content, e);
    crate::inspector_post_process_volume::build(tree, app, state, content, e);
    crate::inspector_render_layers_3d::build(tree, app, state, content, e);
    crate::inspector_particle_2d::build(tree, app, state, content, e, w);
    crate::inspector_particle_3d::build(tree, app, state, content, e, w);
    trail::build(tree, app, state, content, e, w);
    line_renderer_2d::build(tree, app, state, content, e, w);
    crate::inspector_tilemap::build(tree, app, state, content, e, w);
    crate::physics_2d::build_inspector(tree, app, state, content, e, w);
    crate::inspector_skin2d::swap::root(tree, state, app, content, e, w);
    crate::inspector_skin2d::component(tree, app, state, content, e, w);
    crate::inspector_ik2d::component(tree, app, state, content, e, w);
    build_extended_components(tree, app, state, content, e);
    crate::state::audio::ui::build(tree, app, state, content, e, w);
    script::build(tree, app, state, content, e, w);

    if is_primary {
        state.inspector_order.publish(tree, content, e, state);
    }
    crate::inspector_style::sections_with_ratio(tree, content, start, label_ratio);
    if is_primary {
        state.inspector_folds.publish(tree, content, targets);
        prefab::decorate(tree, app, state, content, e, content_w);
    }
    if !effective_query.is_empty() {
        let counts = crate::inspector_pro::toolbar::filter_inspector_sections(tree, content, sections_start, effective_query);
        if is_primary {
            state.inspector_pro.search_match_count.set(Some(counts));
        } else {
            state.inspector_pro.set_secondary_search_match_count(tab_id, Some(counts));
        }
    } else if is_primary {
        state.inspector_pro.search_match_count.set(None);
    } else {
        state.inspector_pro.set_secondary_search_match_count(tab_id, None);
    }

    if is_primary && let Some(ref drag) = state.inspector_pro.comp_drag {
        insert_comp_reorder_line(tree, content, content_w, drag.insert_before.as_deref());
    }
    add_button(tree, state, content, content_w);
    if read_only_secondary {
        disable_secondary_controls(tree, content, sections_start);
    }
    tree.add_child(body, content);
    attach_label_split_strips(tree, state, content, tab_id, content_w, label_ratio);
    crate::panels::inspector_scroll::attach(tree, state, outer, body, tab_id, w, scroll_h, effective_scroll, scroll_max);

    if let (Some(mr), Some(preview)) = (mesh_comp, preview) {
        let meta = resolve_mesh_meta(state, mr.mesh_id);
        let preview = preview.with_renderer(&mr, app.world.get::<me_render::SkinnedMesh3D>(e));
        attach_dual_preview_drawer(tree, outer, state, meta.as_ref(), preview);
    }
    (outer, false)
}

fn attach_label_split_strips(tree: &mut UiTree, state: &EditorState, content: UiNodeId, tab_id: &str, content_w: f32, ratio: f32) {
    if content_w < 260.0 {
        return;
    }
    let label_w = crate::inspector_style::label_width_for(content_w, ratio);
    let strip_id = if crate::panels::inspector_scroll::is_primary(tab_id) {
        crate::panels::inspector_scroll::LABEL_SPLIT_ID.to_owned()
    } else {
        format!("{}_{tab_id}", crate::panels::inspector_scroll::LABEL_SPLIT_ID)
    };
    let active = state.hovered == strip_id
        || state.inspector_pro.pressed_node.as_deref() == Some(strip_id.as_str());
    let Some(sections) = tree.get(content).map(|n| n.children.clone()) else {
        return;
    };
    for sec in sections {
        let Some(rows) = tree.get(sec).and_then(|n| {
            let is_body = matches!(n.kind, WidgetKind::Panel)
                && n.style.direction == FlexDir::Column
                && n.style.height.is_none_or(|h| h > 12.0)
                && !n.name.ends_with("::top")
                && !n.name.starts_with("Fold_")
                && n.name != "InspAddWrap"
                && !n.children.is_empty();
            is_body.then(|| n.children.clone())
        }) else {
            continue;
        };
        for row in rows {
            let Some(row_h) = tree.get(row).and_then(|n| {
                if !matches!(n.kind, WidgetKind::Panel)
                    || n.style.direction != FlexDir::Row
                    || n.children.len() < 2
                {
                    return None;
                }
                let h = n.style.height.unwrap_or(FIELD_H);
                if h < 12.0 {
                    return None;
                }
                let cap = tree.get(n.children[0])?;
                let is_caption = matches!(cap.kind, WidgetKind::Label { .. })
                    && cap.style.flex_grow == 0.0
                    && cap.style.flex_shrink > 0.0
                    && cap.style.width.is_some_and(|cw| (cw - label_w).abs() < 0.5)
                    && (cap.name.ends_with("::caption")
                        || cap.name.ends_with("::lbl")
                        || cap.name.ends_with("::Label"));
                is_caption.then_some(h)
            }) else {
                continue;
            };
            let strip = tree.spawn(
                &strip_id,
                WidgetKind::Panel,
                UiStyle {
                    absolute_pos: Some([(label_w - 0.5).max(0.0), 0.0]),
                    width: Some(5.0),
                    height: Some(row_h),
                    fill_color: pk::CLEAR,
                    ..Default::default()
                },
            );
            if active {
                let line = tree.spawn(
                    format!("{strip_id}::line"),
                    WidgetKind::Panel,
                    UiStyle {
                        absolute_pos: Some([2.0, 0.0]),
                        width: Some(1.0),
                        height: Some(row_h),
                        fill_color: crate::theme_ext::with_alpha(pk::ACCENT, 0.72),
                        hit_test_transparent: true,
                        ..Default::default()
                    },
                );
                tree.add_child(strip, line);
            }
            tree.add_child(row, strip);
        }
    }
}

fn insert_comp_reorder_line(tree: &mut UiTree, content: UiNodeId, content_w: f32, insert_before: Option<&str>) {
    let line = tree.spawn(
        "InspCompReorderLine",
        WidgetKind::Panel,
        UiStyle {
            width: Some(content_w),
            height: Some(2.0),
            flex_shrink: 0.0,
            fill_color: pk::ACCENT,
            corner_radius: 1.0,
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    let Some(mut children) = tree.get(content).map(|n| n.children.clone()) else {
        return;
    };
    let insert_idx = insert_before.and_then(|target| {
        children.iter().position(|&id| {
            let Some(name) = tree.get(id).map(|n| n.name.as_str()) else { return false };
            name == target || name.strip_suffix("::top") == Some(target)
        })
    }).unwrap_or(children.len());
    tree.add_child(content, line);
    children.insert(insert_idx, line);
    tree.reorder_children(content, &children);
}

fn play_notice(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, room: f32) -> f32 {
    const LINE_H: f32 = 17.0;
    if room < LINE_H + 1.0 { return 0.0; }
    let show_hint = room >= LINE_H * 2.0 + 1.0;
    let h = if show_hint { LINE_H * 2.0 } else { LINE_H };
    let banner = tree.spawn("InspectorPlayBanner", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), pad: Some([10.0, 0.0, 10.0, 0.0]),
        gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, fill_color: pk::TITLE_PLAY, ..Default::default()
    });
    let notice = if state.is_paused { format!("Paused (Step #{})", state.play_step_count) } else { "Playing".into() };
    let width = Some((w - 20.0).max(1.0));
    let label = kit::text(tree, "InspectorPlayNotice", &notice, 11.0, pk::PINK, FontKind::Sans, width);
    tree.add_child(banner, label);
    if show_hint {
        let hint = kit::text(tree, "InspectorPlayNotice::Hint", "Scene edits revert on Stop", 11.0, pk::TEXT, FontKind::Sans, width);
        tree.add_child(banner, hint);
    }
    tree.add_child(parent, banner);
    h
}

fn add_button(tree: &mut UiTree, state: &EditorState, content: UiNodeId, w: f32) {
    let sep = kit::hline(tree, "InspAddSep");
    tree.get_mut(sep).unwrap().style.fill_color = crate::inspector_style::EDGE;
    tree.add_child(content, sep);
    let wrap = kit::row(tree, "InspAddWrap", 42.0, 0.0, [14.0, 14.0]);
    tree.set_style(wrap, UiStyle { justify: Some(Align::Center), ..tree.get(wrap).unwrap().style });
    let open_or_flash = state.open_menu == OpenMenu::AddComponent || state.script_ui.flashing("OpenAddCompBtn");
    let highlight = state.hovered == "OpenAddCompBtn" || open_or_flash;
    let add = tree.spawn(
        "OpenAddCompBtn",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row, width: Some((w - 30.0).clamp(100.0, 230.0)), height: Some(24.0), gap: 0.0,
            corner_radius: 3.0, border_width: 1.0, border_color: if open_or_flash { pk::ACCENT } else { pk::BTN_BORDER },
            fill_color: if highlight { pk::BTN_HOVER } else { pk::BTN },
            align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default()
        },
    );
    let pt = kit::text(tree, "OpenAddCompBtn::lbl", "Add Component", 12.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(add, pt);
    tree.add_child(wrap, add);
    tree.add_child(content, wrap);
}

fn node_icon(app: &App, e: me_ecs::Entity) -> (char, [f32; 4]) {
    if app.world.get::<Camera3D>(e).is_some() {
        (ic::VIDEO, pk::IC_CAMERA)
    } else if app.world.get::<DirectionalLight>(e).is_some() {
        (ic::SUN, pk::IC_LIGHT)
    } else if app.world.get::<PointLight>(e).is_some() || app.world.get::<me_render::SpotLight>(e).is_some() {
        (ic::LIGHTBULB, pk::IC_LIGHT)
    } else if let Some(m) = app.world.get::<MeshRenderer>(e) {
        (
            match m.mesh_id {
                0 => ic::BOX,
                1 => ic::CIRCLE,
                2 => ic::SQUARE,
                3 => ic::SHAPES,
                4 => ic::DATABASE,
                5 => ic::MAXIMIZE_2,
                _ => ic::HEXAGON,
            },
            pk::IC_MESH,
        )
    } else {
        (ic::BOX, pk::IC_NODE)
    }
}

fn vec3_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, prefix: &str, label: &str, v: [Option<f32>; 3], locked: bool) {
    let (row, axes) = crate::insp_widgets::property_rows(tree, parent, &format!("{prefix}_Row"), label, 3.0 * 54.0 + 2.0 * 4.0, 4.0);
    if prefix == "Scale" {
        let lb = kit::icon_btn(
            tree,
            state,
            "InspUniformScaleBtn",
            if state.uniform_scale_lock { ic::LOCK } else { ic::LOCK_OPEN },
            20.0,
            11.0,
            state.uniform_scale_lock,
            if state.uniform_scale_lock { pk::PINK } else { pk::MUTED },
        );
        tree.add_child(row, lb);
        if row == axes {
            let caption = tree.get(row).unwrap().children[0];
            let style = tree.get(caption).unwrap().style;
            tree.set_style(caption, UiStyle { width: style.width.map(|w| w - 24.0), flex_shrink: 0.0, ..style });
        }
    }
    let mut error_axis = None;
    for (ax, color, val) in [("X", pk::AXIS_X, v[0]), ("Y", pk::AXIS_Y, v[1]), ("Z", pk::AXIS_Z, v[2])] {
        let id = format!("Scrub_{prefix}_{ax}");
        let axis = Some((ax, color));
        let invalid = match val {
            Some(v) => crate::insp_widgets::number_box(tree, state, axes, &id, v, axis),
            None => crate::insp_widgets::number_text(tree, state, axes, &id, transforms::MIXED.into(), false, axis),
        };
        if locked && let Some(&field) = tree.get(axes).unwrap().children.last() { crate::inspector_components::physics_3d::make_readonly(tree, field); }
        if invalid { error_axis = Some(ax); }
    }
    if let Some(axis) = error_axis {
        crate::insp_widgets::property_message(tree, parent, &format!("{prefix}_Error"), &format!("{label} {axis}: enter a finite number."), pk::ERR);
    }
}
