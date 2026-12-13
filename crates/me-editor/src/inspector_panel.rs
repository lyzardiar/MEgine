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
#[path = "inspector_script_actions.rs"]
pub(crate) mod script_actions;
#[path = "script_ui_state.rs"]
pub(crate) mod script_ui;

use crate::insp_widgets::{
    checkbox_box, checkbox_row, color_swatch_btn, component_header, field_box, fmt_num,
    picker_field, prop_row, section_body, slider_row, FIELD_H,
};
use crate::inspector_components::{build_asset_inspector, build_extended_components};
use crate::kit;
use crate::mesh_inspector::{
    PreviewDrawerLayout, attach_dual_preview_drawer, build_unity_mesh_sections, resolve_mesh_meta,
};
use crate::state::{layer_name, quat_to_euler_deg, EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::LocalTransform;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight};
#[path = "inspector_prefab.rs"]
pub(crate) mod prefab;
#[path = "inspector_prefab_nested_asset.rs"]
pub(crate) mod nested_asset;
#[path = "inspector_asset_lock.rs"]
pub(crate) mod asset_lock;

use me_scene::{SceneActive, SceneLayer, SceneName, SceneStatic, SceneTag};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

pub fn build_inspector(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    if !asset_lock::selected_preview(state).is_some_and(crate::timeline_2d_actions::is_clip) {
        state.asset_preview.clip.take();
    }
    state.inspector_folds.clear_layout();
    state.inspector_order.clear_layout();
    state.script_ui.focus_order.borrow_mut().clear();
    crate::inspector_camera_follow_2d::clear_layout(state);
    crate::inspector_camera_stack_2d::clear_layout(state);
    state.lod_inspector.clear_layout();
    state.audio.focus_order.borrow_mut().clear();
    if state.audio.deferred.is_some() && let Some(draft) = &state.audio.draft {
        return crate::state::audio::importer_ui::build(tree, app, state, &draft.path, w, h);
    }
    if state.multi_selected() && !state.inspector_locked {
        let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle {
            width: Some(w), height: Some(h), direction: FlexDir::Column, gap: 8.0,
            pad: Some([12.0; 4]), fill_color: pk::SIDE, clip_children: true, ..Default::default()
        });
        let count = format!("{} GameObjects selected", state.selected_entities().len());
        let name = state.selected.and_then(|e| app.world.get::<SceneName>(e)).map_or("Unnamed", |name| name.0.as_str());
        let primary = format!("Primary  {name}");
        for (id, text, color) in [
            ("InspSelectionCount", count.as_str(), pk::HI),
            ("InspSelectionPrimary", primary.as_str(), pk::TEXT),
            ("InspSelectionHint", "Ctrl-click to toggle selection", pk::MUTED),
            ("InspSelectionEdit", "Select one object to edit components", pk::MUTED),
        ] {
            let row = kit::text(tree, id, text, 12.0, color, FontKind::Sans, Some((w - 24.0).max(1.0)));
            tree.add_child(body, row);
        }
        return body;
    }
    if state.inspector_locked && let Some(asset) = &state.locked_asset {
        return asset_lock::build(tree, state, asset, w, h);
    }
    if crate::state::input_actions_editor::inspector_selected(state) {
        use crate::state::input_actions_editor::{Surface, build};
        return build(tree, app, state, Surface::Inspector, w, h);
    }
    if state.script_debug.paused.is_none() && crate::inspector_skin2d::swap::asset_selected(state) && let Some(path) = &state.selected_asset
        && let Some(body) = crate::inspector_skin2d::swap::asset(tree, state, path, w, h) { return body; }
    if state.script_debug.paused.is_none() && crate::inspector_skin2d::selected(state) && let Some(path) = &state.selected_asset {
        return crate::inspector_skin2d::asset(tree, state, path, w, h);
    }
    if state.script_debug.paused.is_none() && crate::inspector_panel::tile_inspector_actions::is_selected(state) && let Some(path) = &state.selected_asset {
        return crate::inspector_panel::tile_inspector_ui::build(tree, state, path, w, h);
    }
    if state.script_debug.paused.is_none() && crate::rule_tile_actions::is_selected(state) && let Some(path) = &state.selected_asset {
        return crate::rule_tile_ui::build(tree, state, path, w, h);
    }
    if crate::rule_tile_variant::is_selected(state) && let Some(path) = &state.selected_asset {
        return crate::rule_tile_variant::ui::build(tree, state, path, w, h);
    }
    if let Some(path) = prefab::variant_asset::selected(state)
        && let Some(panel) = prefab::variant_asset::build(tree, state, path, w, h)
    {
        return panel;
    }
    if let Some(panel) = nested_asset::build(tree, state, w, h) { return panel; }
    if let Some(asset_path) = asset_lock::selected_preview(state) {
        if me_asset::physics_material_2d::is_material_path(asset_path) {
            return crate::physics_material_2d::asset::build(tree, app, state, asset_path, w, h);
        }
        if crate::state::audio::is_audio(asset_path) || crate::state::audio::unsupported(asset_path) {
            return crate::state::audio::importer_ui::build(tree, app, state, asset_path, w, h);
        }
        if crate::timeline_2d_actions::is_clip(asset_path) {
            return crate::inspector_anim2d::asset(tree, state, asset_path, w, h);
        }
        if crate::canvas_ops::image_asset(asset_path) {
            return crate::sprite_importer::build(tree, state, asset_path, w, h);
        }
        if crate::render_texture_actions::is_asset(asset_path) { return crate::render_texture_ui::build_asset(tree, app, state, asset_path, w, h); }
        if crate::sprite_atlas_ui::is_atlas(asset_path) {
            return crate::sprite_atlas_ui::build(tree, state, asset_path, w, h);
        }
        if crate::font_importer::recognizes(asset_path) { return crate::font_importer::build(tree, app, state, asset_path, w, h); }
        if crate::localization_actions::is_table(asset_path) { return crate::localization_table_ui::build(tree, app, state, asset_path, w, h); }
        if crate::asset_db::typed_material::is_asset(asset_path) {
            return crate::asset_db::typed_material::build(tree, app, state, asset_path, w, h);
        }
        if crate::surface_preview::supports(asset_path) {
            return crate::surface_preview::build(tree, state, asset_path, w, h);
        }
        return build_asset_inspector(tree, state, asset_path, w, h);
    }

    let sel = state.inspected_entity().filter(|e| app.world.get_entity(*e).is_ok());
    let mesh_comp = sel.and_then(|e| app.world.get::<MeshRenderer>(e).copied());
    let outer = tree.spawn(
        "InspectorOuter",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::SIDE, flex_shrink: 0.0, ..Default::default() },
    );

    let lock_h = crate::script_debug_ui::inspector_lock(tree, outer, state, w);
    let mut room = h - lock_h;
    if sel.is_some() && state.is_playing && state.script_debug.paused.is_none() {
        let preview_header = mesh_comp.map_or(0.0, |_| PreviewDrawerLayout::new(state, w, 0.0, false).height());
        room -= play_notice(tree, outer, state, w, room - preview_header);
    }
    let preview = mesh_comp.map(|_| PreviewDrawerLayout::new(state, w, room - 80.0, false));
    let scroll_h = (room - preview.map_or(0.0, PreviewDrawerLayout::height)).max(1.0);
    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(scroll_h), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let Some(e) = sel else {
        let pad = kit::fixed(tree, "InspEmpty::pad", 1.0, (h * 0.32).max(20.0));
        tree.add_child(body, pad);
        for (id, s, c) in [("InspEmpty::t", "No selection", pk::TEXT), ("InspEmpty::s", "Select a GameObject or Asset", pk::MUTED)] {
            let t = tree.spawn(
                id,
                WidgetKind::Label { text: s.into(), font_size: 12.5 },
                UiStyle { height: Some(22.0), text_color: c, text_align: TextAlign::Center, ellipsis: true, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(body, t);
        }
        tree.add_child(outer, body);
        return outer;
    };

    let content = tree.spawn(
        "InspectorContent",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 0.0, corner_radius: 0.0, absolute_pos: Some([0.0, -state.prefab_ui.reveal_scroll.get().or(state.script_ui.reveal_scroll.get()).unwrap_or(state.insp_scroll).max(0.0)]), width: Some(w), ..Default::default() },
    );
    prefab::build_banner(tree, app, state, content, e, w);
    crate::inspector_virtual_list::banner(tree, app, state, content, e, w);

    // Unity Header Row 1: [x] Active | Icon | Editable Name | [ ] Static
    let name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
    let active = app.world.get::<SceneActive>(e).map(|a| a.0).unwrap_or(true);
    let is_static = app.world.get::<SceneStatic>(e).map(|s| s.0).unwrap_or(false);
    let ui = app.world.get::<me_scene::RectTransform>(e).is_some();
    let hdr = kit::row(tree, "InspNameRow", if ui { 30.0 } else { 36.0 }, 6.0, [10.0, 10.0]);
    let act_cb = checkbox_box(tree, "InspActiveToggle", active);
    tree.add_child(hdr, act_cb);
    prefab::decorate_header_field(tree, app, state, e, w, "active");
    let (glyph, color) = node_icon(app, e);
    let i = kit::icon(tree, "InspNameRow::ic", glyph, 14.0, color);
    tree.add_child(hdr, i);
    if state.focused_input == FocusedInput::InspectorName {
        let inp = tree.spawn(
            "InspEntityName",
            WidgetKind::TextInput {
                value: state.insp_name_draft.clone(),
                placeholder: "Name".into(),
                focused: true,
                ime_preedit: state.ime_preedit.clone(),
            },
            UiStyle {
                flex_grow: 1.0,
                width: Some(0.0),
                height: Some(FIELD_H),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: pk::PINK,
                fill_color: pk::INPUT,
                text_color: pk::WHITE,
                text_align: TextAlign::Left,
                font_size: 12.5,
                pad: Some([8.0, 0.0, 6.0, 0.0]),
                ..Default::default()
            },
        );
        tree.add_child(hdr, inp);
    } else {
        let field = field_box(tree, "InspEntityName", state.hovered == "InspEntityName");
        let t = kit::text_grow(tree, "InspEntityName::lbl", &name, 12.5, pk::HI, FontKind::Sans);
        tree.add_child(field, t);
        tree.add_child(hdr, field);
    }
    prefab::decorate_header_field(tree, app, state, e, w, "name");
    let st_cb = checkbox_box(tree, "InspStaticToggle", is_static);
    tree.add_child(hdr, st_cb);
    let st_lbl = kit::text(tree, "InspStaticToggle::lbl", "Static", 11.0, if is_static { pk::HI } else { pk::MUTED }, FontKind::Sans, None);
    tree.add_child(hdr, st_lbl);
    tree.add_child(content, hdr);

    // Unity Header Row 2: Tag dropdown | Layer dropdown
    let tag_str = app.world.get::<SceneTag>(e).map(|t| if t.0.is_empty() { "Untagged" } else { t.0.as_str() }).unwrap_or("Untagged");
    let layer = app.world.get::<SceneLayer>(e).map_or(0, |l| l.0);
    let physics_3d = crate::inspector_components::physics_3d::has_physics(&app.world, e);
    let physics = physics_3d || crate::physics_2d::has_physics(&app.world, e);
    let layer_str = if let Some(name) = state.tag_layers.layer(state, layer) {
        format!("{name} ({layer})")
    } else if !physics_3d && !physics && !crate::state::UNITY_LAYERS.iter().any(|&(id, _)| id == layer) {
        format!("Layer {layer}")
    } else if physics_3d { crate::inspector_components::physics_3d::layer_label(layer) } else if physics { crate::physics_2d::layer_label(layer) } else { layer_name(layer).into() };
    let meta = kit::row(tree, "InspTagLayerRow", 30.0, 6.0, [if ui && w >= 300.0 { 34.0 } else { 10.0 }, 10.0]);
    let tl = kit::text(tree, "InspTag::l", "Tag", 11.5, pk::MUTED, FontKind::Sans, None);
    let tf = picker_field(tree, state, "InspTagPick", None, tag_str, state.open_menu == OpenMenu::TagPick);
    let ll = kit::text(tree, "InspLayer::l", "Layer", 11.5, pk::MUTED, FontKind::Sans, None);
    let layer_id = if physics_3d { "InspLayerBtn" } else if physics && state.is_playing { "InspLayerPick::readonly" } else { "InspLayerPick" };
    let lf = picker_field(tree, state, layer_id, None, &layer_str, matches!(state.open_menu, OpenMenu::LayerPick | OpenMenu::PhysicsLayers | OpenMenu::Physics3dLayers));
    if physics_3d && state.is_playing { crate::inspector_components::physics_3d::make_readonly(tree, lf); }
    if physics_3d && layer > 31 { tree.set_style(lf, UiStyle { border_color: pk::ERR, ..tree.get(lf).unwrap().style }); }
    tree.add_child(meta, tl);
    tree.add_child(meta, tf);
    tree.add_child(content, meta);
    let layer_row = if (physics || ui) && w < 260.0 {
        let row = kit::row(tree, "InspPhysicsLayerRow", 28.0, 6.0, [10.0, 10.0]);
        tree.add_child(content, row);
        row
    } else { meta };
    tree.add_child(layer_row, ll);
    tree.add_child(layer_row, lf);

    // Transform component (with Unity `⋮` kebab menu!)
    if let Some(tr) = app.world.get::<LocalTransform>(e).filter(|_| app.world.get::<me_scene::RectTransform>(e).is_none()
        && app.world.get::<me_ecs::tilemap::Tilemap>(e).is_none()
        && (!state.is_playing || app.world.get::<me_ecs::tilemap::Grid2D>(e).is_none())
        || app.world.get::<me_scene::UiCanvas>(e).is_some_and(|canvas| canvas.render_mode == me_scene::CanvasRenderMode::WorldSpace)) {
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
        if open {
            let sec = section_body(tree, "InspTransformBody");
            tree.add_child(content, sec);
            vec3_row(tree, state, sec, "Pos", "Position", tr.translation, false);
            vec3_row(tree, state, sec, "Rot", "Rotation", quat_to_euler_deg(tr.rotation), false);
            vec3_row(tree, state, sec, "Scale", "Scale", tr.scale, true);
        }
    }

    crate::inspector_sorting_group::build(tree, app, state, content, e, w);

    // 3-Part Unity Mesh Filter + Mesh Renderer + Material foldouts
    if let Some(ref mr) = mesh_comp {
        build_unity_mesh_sections(tree, app, state, content, e, mr);
    } else {
        crate::inspector_skinned_3d::entity_section(tree, app, state, content, e, w);
    }

    // DirectionalLight / PointLight components
    if let Some(dl) = app.world.get::<DirectionalLight>(e) {
        let open = !state.fold_directional_light;
        component_header(tree, state, content, "Fold_DirLight", Some((ic::SUN, pk::IC_LIGHT)), "Directional Light", open, Some(("CompMenu_DirLight", ic::MORE_VERTICAL)));
        if open {
            let sec = section_body(tree, "InspDirLightBody");
            let r = prop_row(tree, sec, "DirLightColorRow", "Color");
            let sw = color_swatch_btn(tree, state, "OpenColor_DirLight", [dl.color[0], dl.color[1], dl.color[2], 1.0]);
            tree.add_child(r, sw);
            slider_row(tree, sec, "Slider_DirLightIntensity", "Intensity", dl.intensity, 0.0, 10.0);
            checkbox_row(tree, sec, "DirLightShadowsToggle", "Cast Shadows", dl.cast_shadows);
            tree.add_child(content, sec);
        }
    }
    if let Some(pl) = app.world.get::<PointLight>(e) {
        let open = !state.fold_point_light;
        component_header(tree, state, content, "Fold_PointLight", Some((ic::LIGHTBULB, pk::IC_LIGHT)), "Point Light", open, Some(("CompMenu_PointLight", ic::MORE_VERTICAL)));
        if open {
            let sec = section_body(tree, "InspPtLightBody");
            let r = prop_row(tree, sec, "PointLightColorRow", "Color");
            let sw = color_swatch_btn(tree, state, "OpenColor_PointLight", [pl.color[0], pl.color[1], pl.color[2], 1.0]);
            tree.add_child(r, sw);
            slider_row(tree, sec, "Slider_PointLightIntensity", "Intensity", pl.intensity, 0.0, 40.0);
            slider_row(tree, sec, "Slider_LightRange", "Range", pl.range, 0.5, 60.0);
            point_shadow::draw(tree, sec, app, state, e);
            tree.add_child(content, sec);
        }
    }

    if let Some(light) = app.world.get::<me_render::SpotLight>(e) {
        let open = !state.fold_light;
        component_header(tree, state, content, "Fold_SpotLight", Some((ic::LIGHTBULB, pk::IC_LIGHT)), "Spot Light", open, Some(("CompMenu_SpotLight", ic::MORE_VERTICAL)));
        if open {
            let sec = section_body(tree, "InspSpotLightBody");
            checkbox_row(tree, sec, "SpotEnabledToggle", "Enabled", light.enabled);
            checkbox_row(tree, sec, "SpotShadowsToggle", "Cast Shadows", light.cast_shadows);
            for (id, caption, value, min, max) in [
                ("Slider_SpotIntensity", "Intensity", light.intensity, 0.0, 100.0),
                ("Slider_SpotRange", "Range", light.range, 0.05, 60.0),
                ("Slider_SpotInnerAngle", "Inner Angle", light.inner_angle_deg, 0.0, 179.0),
                ("Slider_SpotOuterAngle", "Outer Angle", light.outer_angle_deg, 1.0, 179.0),
                ("Slider_SpotRed", "Red", light.color[0], 0.0, 1.0),
                ("Slider_SpotGreen", "Green", light.color[1], 0.0, 1.0),
                ("Slider_SpotBlue", "Blue", light.color[2], 0.0, 1.0),
                ("Slider_SpotShadowBias", "Shadow Bias", light.shadow_bias, 0.0, 0.05),
                ("Slider_SpotShadowNear", "Shadow Near", light.shadow_near, 0.05, 2.0),
            ] {
                let row = crate::insp_widgets::property_rows(tree, sec, &format!("{id}_Row"), caption, 88.0, 4.0).1;
                let slider = tree.spawn(id, WidgetKind::Slider { label: format!("{value:.3}"), value, min, max },
                    UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(FIELD_H), corner_radius: 3.0, fill_color: pk::INPUT, ..Default::default() });
                tree.add_child(row, slider);
            }
            tree.add_child(content, sec);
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
                slider_row(tree, sec, "Slider_CamFov", "Field of View", cam.fov_y_degrees, 20.0, 120.0);
            }
            slider_row(tree, sec, "Slider_CamNear", "Near Clip", cam.near, 0.02, 5.0);
            slider_row(tree, sec, "Slider_CamFar", "Far Clip", cam.far, 20.0, 2000.0);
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

    state.inspector_order.publish(tree, content, e, state);
    state.inspector_folds.publish(tree, content, e);
    prefab::decorate(tree, app, state, content, e, w);

    // + Add Component button
    let sep = kit::hline(tree, "InspAddSep");
    tree.add_child(content, sep);
    let wrap = kit::row(tree, "InspAddWrap", 50.0, 0.0, [14.0, 14.0]);
    if ui { tree.set_style(wrap, UiStyle { justify: Some(Align::Center), ..tree.get(wrap).unwrap().style }); }
    let add = tree.spawn(
        "OpenAddCompBtn",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            flex_grow: if ui { 0.0 } else { 1.0 },
            width: ui.then_some(230.0_f32.min(w - 28.0)),
            height: Some(28.0),
            gap: 6.0,
            corner_radius: 5.0,
            border_width: 1.0,
            border_color: pk::INPUT_BORDER,
            fill_color: if state.hovered == "OpenAddCompBtn" || state.open_menu == OpenMenu::AddComponent || state.script_ui.flashing("OpenAddCompBtn") { pk::HOVER } else if ui { pk::PRESSED } else { pk::CLEAR },
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            ..Default::default()
        },
    );
    let pi = kit::icon(tree, "OpenAddCompBtn::ic", ic::PLUS, 13.0, pk::HI);
    let pt = kit::text(tree, "OpenAddCompBtn::lbl", "Add Component", 12.5, pk::HI, FontKind::Sans, None);
    tree.add_child(add, pi);
    tree.add_child(add, pt);
    tree.add_child(wrap, add);
    tree.add_child(content, wrap);
    tree.add_child(body, content);
    tree.add_child(outer, body);

    if let (Some(mr), Some(preview)) = (mesh_comp, preview) {
        let meta = resolve_mesh_meta(state, mr.mesh_id);
        let preview = preview.with_renderer(&mr, app.world.get::<me_render::SkinnedMesh3D>(e));
        attach_dual_preview_drawer(tree, outer, state, meta.as_ref(), preview);
    }
    outer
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

fn vec3_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, prefix: &str, label: &str, v: [f32; 3], scale_lock: bool) {
    let (row, axes) = crate::insp_widgets::property_rows(tree, parent, &format!("{prefix}_Row"), label, 3.0 * 54.0 + 3.0 * 8.0 + 20.0, 4.0);
    let mut error_axis = None;
    for (ax, color, val) in [("X", pk::AXIS_X, v[0]), ("Y", pk::AXIS_Y, v[1]), ("Z", pk::AXIS_Z, v[2])] {
        let field_key = format!("{prefix}_{ax}");
        let id = format!("Scrub_{field_key}");
        let editing = state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(field_key.as_str());
        let invalid = editing && crate::inspector_actions::finite_number(&state.numeric_draft).is_none();
        if invalid { error_axis = Some(ax); }
        let f = tree.spawn(
            id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                flex_grow: 1.0,
                width: Some(0.0),
                height: Some(FIELD_H),
                gap: 4.0,
                pad: Some([4.0, 0.0, 3.0, 0.0]),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: if invalid { pk::ERR } else if editing { pk::PINK } else { pk::INPUT_BORDER },
                fill_color: pk::INPUT,
                align_items: Some(Align::Center),
                ..Default::default()
            },
        );
        let a = kit::text(tree, format!("{id}::ax"), ax, 10.5, color, FontKind::SansSemibold, None);
        tree.add_child(f, a);
        if editing {
            let inp = tree.spawn(
                format!("{id}::inp"),
                WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: "0".into(), focused: true, ime_preedit: state.ime_preedit.clone() },
                UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(20.0), text_color: pk::WHITE, text_align: TextAlign::Left, font_size: 12.0, ..Default::default() },
            );
            tree.add_child(f, inp);
        } else {
            let t = kit::text_grow(tree, format!("{id}::v"), &fmt_num(val), 12.0, pk::HI, FontKind::Sans);
            tree.add_child(f, t);
        }
        tree.add_child(axes, f);
    }
    if scale_lock {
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
    } else if row == axes {
        let slot = tree.spawn(format!("{prefix}_Row::lock-slot"), WidgetKind::Panel, UiStyle { width: Some(20.0), flex_shrink: 0.0, hit_test_transparent: true, ..Default::default() });
        tree.add_child(row, slot);
    }
    if let Some(axis) = error_axis {
        crate::insp_widgets::property_message(tree, parent, &format!("{prefix}_Error"), &format!("{label} {axis}: enter a finite number."), pk::ERR);
    }
}
