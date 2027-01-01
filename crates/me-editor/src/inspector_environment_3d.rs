//! Inspector UI and TransactionLog actions for Wave 8 3D environment components:
//! `WaterSurface3D`, `FoliageSway3D`, and `InstancedFoliage3D`.

use crate::insp_widgets::{checkbox_row, component_header, section_body, slider_row_editable as slider_row};
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::{FoliageInstance3D, FoliageSway3D, InstancedFoliage3D, MAX_FOLIAGE_INSTANCES, WaterSurface3D};
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

pub(crate) const ADD_WATER: &str = "AddComp_WaterSurface3D";
pub(crate) const ADD_SWAY: &str = "AddComp_FoliageSway3D";
pub(crate) const ADD_FOLIAGE: &str = "AddComp_InstancedFoliage3D";

pub(crate) fn set_water(state: &mut EditorState, app: &mut App, entity: Entity, water: Option<WaterSurface3D>, label: &str) -> bool {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) { return false; }
    state.commit_tx(app, TransactionBatch {
        label: label.into(),
        ops: vec![SceneOp::SetWaterSurface3D { entity_bits: entity.to_bits(), water: water.map(Box::new) }],
    }).is_some()
}

pub(crate) fn set_foliage_sway(state: &mut EditorState, app: &mut App, entity: Entity, sway: Option<FoliageSway3D>, label: &str) -> bool {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) { return false; }
    state.commit_tx(app, TransactionBatch {
        label: label.into(),
        ops: vec![SceneOp::SetFoliageSway3D { entity_bits: entity.to_bits(), sway: sway.map(Box::new) }],
    }).is_some()
}

pub(crate) fn set_instanced_foliage(state: &mut EditorState, app: &mut App, entity: Entity, foliage: Option<InstancedFoliage3D>, label: &str) -> bool {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) { return false; }
    state.commit_tx(app, TransactionBatch {
        label: label.into(),
        ops: vec![SceneOp::SetInstancedFoliage3D { entity_bits: entity.to_bits(), foliage: foliage.map(Box::new) }],
    }).is_some()
}

/// Add Component menu items wired into `menus.rs`.
pub(crate) fn component_menu_entries(app: &App, state: &EditorState, target: Option<Entity>, enabled: bool) -> Vec<MenuEntry> {
    let locked = target.is_some_and(|e| state.locked_entities.contains(&e.to_bits()));
    let can_add = enabled && target.is_some() && !state.is_playing && !locked;
    let entry = |id, icon, label, present| {
        let hint = if present { "Already added" } else if locked { "GameObject is locked" } else { "" };
        item_ex(id, Some(icon), label, hint, can_add && !present, false)
    };
    vec![
        entry(ADD_WATER, ic::GLOBE, "Water Surface 3D", target.is_some_and(|e| app.world.get::<WaterSurface3D>(e).is_some())),
        entry(ADD_SWAY, ic::SPARKLES, "Foliage Sway 3D", target.is_some_and(|e| app.world.get::<FoliageSway3D>(e).is_some())),
        entry(ADD_FOLIAGE, ic::LAYERS, "Instanced Foliage 3D", target.is_some_and(|e| app.world.get::<InstancedFoliage3D>(e).is_some())),
    ]
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    if let Some(water) = app.world.get::<WaterSurface3D>(entity) {
        build_water(tree, state, parent, water);
    }
    if let Some(sway) = app.world.get::<FoliageSway3D>(entity) {
        build_sway(tree, state, parent, sway);
    }
    if let Some(foliage) = app.world.get::<InstancedFoliage3D>(entity) {
        build_foliage(tree, state, parent, foliage);
    }
}

fn build_water(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, water: &WaterSurface3D) {
    let open = !state.canvas_fields_folded.contains("Fold_WaterSurface3D");
    component_header(tree, state, parent, "Fold_WaterSurface3D", Some((ic::GLOBE, pk::INFO)), "Water Surface 3D", open, Some(("CompMenu_WaterSurface3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspWater3DBody");
    tree.add_child(parent, sec);
    checkbox_row(tree, sec, "WaterEnabledToggle", "Enabled", water.enabled);
    slider_row(tree, state, sec, "Slider_WaterShallowR", "Shallow R", water.shallow_color[0], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterShallowG", "Shallow G", water.shallow_color[1], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterShallowB", "Shallow B", water.shallow_color[2], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterDeepR", "Deep R", water.deep_color[0], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterDeepG", "Deep G", water.deep_color[1], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterDeepB", "Deep B", water.deep_color[2], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterDepthFade", "Depth Fade", water.depth_fade_distance, 0.05, 50.0);
    slider_row(tree, state, sec, "Slider_WaterWaveSpeed", "Wave Speed", water.wave_speed, 0.0, 10.0);
    slider_row(tree, state, sec, "Slider_WaterWaveScale", "Wave Scale", water.wave_scale, 0.05, 10.0);
    slider_row(tree, state, sec, "Slider_WaterWaveAmp", "Wave Amp", water.wave_amplitude, 0.0, 2.0);
    slider_row(tree, state, sec, "Slider_WaterNormalStr", "Normal Strength", water.normal_strength, 0.0, 3.0);
    slider_row(tree, state, sec, "Slider_WaterRefract", "Refraction", water.refraction_strength, 0.0, 0.25);
    slider_row(tree, state, sec, "Slider_WaterFresnel", "Fresnel Power", water.fresnel_power, 0.5, 12.0);
    slider_row(tree, state, sec, "Slider_WaterRoughness", "Roughness", water.specular_roughness, 0.02, 1.0);
    slider_row(tree, state, sec, "Slider_WaterFoamDepth", "Foam Depth", water.foam_depth, 0.0, 5.0);
    slider_row(tree, state, sec, "Slider_WaterFoamR", "Foam R", water.foam_color[0], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterFoamG", "Foam G", water.foam_color[1], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterFoamB", "Foam B", water.foam_color[2], 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_WaterSizeX", "Plane Size X", water.plane_size[0], 0.5, 200.0);
    slider_row(tree, state, sec, "Slider_WaterSizeZ", "Plane Size Z", water.plane_size[1], 0.5, 200.0);
    slider_row(tree, state, sec, "Slider_WaterSubdiv", "Subdivisions", water.subdivisions as f32, 2.0, 128.0);
    let rem = kit::text_btn(tree, state, "Remove_WaterSurface3D", None, "Remove Water Surface", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn build_sway(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, sway: &FoliageSway3D) {
    let open = !state.canvas_fields_folded.contains("Fold_FoliageSway3D");
    component_header(tree, state, parent, "Fold_FoliageSway3D", Some((ic::SPARKLES, pk::OK)), "Foliage Sway 3D", open, Some(("CompMenu_FoliageSway3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspFoliageSwayBody");
    tree.add_child(parent, sec);
    checkbox_row(tree, sec, "FoliageSwayEnabledToggle", "Enabled", sway.enabled);
    slider_row(tree, state, sec, "Slider_SwayBend", "Bend Amplitude", sway.bend_amplitude, 0.0, 2.0);
    slider_row(tree, state, sec, "Slider_SwayFlutter", "Flutter Amplitude", sway.flutter_amplitude, 0.0, 1.0);
    slider_row(tree, state, sec, "Slider_SwayPivotY", "Pivot Y", sway.height_pivot_y, -10.0, 10.0);
    slider_row(tree, state, sec, "Slider_SwayPhase", "Phase Offset", sway.phase_offset, -10.0, 10.0);
    let rem = kit::text_btn(tree, state, "Remove_FoliageSway3D", None, "Remove Foliage Sway", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn build_foliage(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, foliage: &InstancedFoliage3D) {
    let open = !state.canvas_fields_folded.contains("Fold_InstancedFoliage3D");
    component_header(tree, state, parent, "Fold_InstancedFoliage3D", Some((ic::LAYERS, pk::OK)), "Instanced Foliage 3D", open, Some(("CompMenu_InstancedFoliage3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspInstancedFoliageBody");
    tree.add_child(parent, sec);
    checkbox_row(tree, sec, "InstancedFoliageEnabledToggle", "Enabled", foliage.enabled);
    let count = kit::text(tree, "InstancedFoliageCount", &format!("{} / {MAX_FOLIAGE_INSTANCES} instances", foliage.instances.len()), 11.5, pk::MUTED, FontKind::Sans, None);
    tree.add_child(sec, count);
    let row = kit::row(tree, "InstancedFoliageActions", 24.0, 6.0, [0.0; 2]);
    tree.add_child(sec, row);
    let scatter = kit::text_btn(tree, state, "Btn_FoliageScatterGrid", None, "Scatter Grid", false, 22.0, true, false, pk::TEXT);
    let clear = kit::text_btn(tree, state, "Btn_FoliageClearInstances", None, "Clear", false, 22.0, true, false, pk::MUTED);
    tree.add_child(row, scatter);
    tree.add_child(row, clear);
    let rem = kit::text_btn(tree, state, "Remove_InstancedFoliage3D", None, "Remove Instanced Foliage", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn scatter_grid_instances() -> Vec<FoliageInstance3D> {
    let side = 4usize;
    let spacing = 2.0f32;
    let half = (side - 1) as f32 * spacing * 0.5;
    let mut out = Vec::with_capacity(side * side);
    for z in 0..side {
        for x in 0..side {
            let idx = (z * side + x) as f32;
            out.push(FoliageInstance3D {
                position: [x as f32 * spacing - half, 0.0, z as f32 * spacing - half],
                rotation_y: idx * 0.7853982,
                scale: [1.0; 3],
                phase_offset: idx * 0.37,
            });
        }
    }
    out
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(fold) = ["Fold_WaterSurface3D", "Fold_FoliageSway3D", "Fold_InstancedFoliage3D"].into_iter().find(|&f| f == name) {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    let Some(entity) = state.inspected_entity() else {
        return matches!(name, ADD_WATER | ADD_SWAY | ADD_FOLIAGE | "Remove_WaterSurface3D" | "Remove_FoliageSway3D" | "Remove_InstancedFoliage3D");
    };
    match name {
        ADD_WATER => {
            if app.world.get::<WaterSurface3D>(entity).is_none() {
                set_water(state, app, entity, Some(WaterSurface3D::default()), "Add Water Surface 3D");
            }
            state.close_menus();
        }
        ADD_SWAY => {
            if app.world.get::<FoliageSway3D>(entity).is_none() {
                set_foliage_sway(state, app, entity, Some(FoliageSway3D::default()), "Add Foliage Sway 3D");
            }
            state.close_menus();
        }
        ADD_FOLIAGE => {
            if app.world.get::<InstancedFoliage3D>(entity).is_none() {
                set_instanced_foliage(state, app, entity, Some(InstancedFoliage3D::default()), "Add Instanced Foliage 3D");
            }
            state.close_menus();
        }
        "Remove_WaterSurface3D" => { set_water(state, app, entity, None, "Remove Water Surface 3D"); }
        "Remove_FoliageSway3D" => { set_foliage_sway(state, app, entity, None, "Remove Foliage Sway 3D"); }
        "Remove_InstancedFoliage3D" => { set_instanced_foliage(state, app, entity, None, "Remove Instanced Foliage 3D"); }
        "WaterEnabledToggle" => {
            if let Some(mut water) = app.world.get::<WaterSurface3D>(entity).copied() {
                water.enabled = !water.enabled;
                set_water(state, app, entity, Some(water), "Toggle Water Surface 3D");
            }
        }
        "FoliageSwayEnabledToggle" => {
            if let Some(mut sway) = app.world.get::<FoliageSway3D>(entity).copied() {
                sway.enabled = !sway.enabled;
                set_foliage_sway(state, app, entity, Some(sway), "Toggle Foliage Sway 3D");
            }
        }
        "InstancedFoliageEnabledToggle" => {
            if let Some(mut foliage) = app.world.get::<InstancedFoliage3D>(entity).cloned() {
                foliage.enabled = !foliage.enabled;
                set_instanced_foliage(state, app, entity, Some(foliage), "Toggle Instanced Foliage 3D");
            }
        }
        "Btn_FoliageScatterGrid" => {
            if let Some(mut foliage) = app.world.get::<InstancedFoliage3D>(entity).cloned() {
                foliage.instances = scatter_grid_instances();
                set_instanced_foliage(state, app, entity, Some(foliage), "Scatter Foliage Grid");
            }
        }
        "Btn_FoliageClearInstances" => {
            if let Some(mut foliage) = app.world.get::<InstancedFoliage3D>(entity).cloned() {
                foliage.instances.clear();
                set_instanced_foliage(state, app, entity, Some(foliage), "Clear Foliage Instances");
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn slider(name: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("Slider_Water") && !name.starts_with("Slider_Sway") { return false; }
    if !t.is_finite() { return true; }
    let t = t.clamp(0.0, 1.0);
    let Some(entity) = state.inspected_entity() else { return true; };
    if name.starts_with("Slider_Water") {
        let Some(mut water) = app.world.get::<WaterSurface3D>(entity).copied() else { return false; };
        match name {
            "Slider_WaterShallowR" => water.shallow_color[0] = t,
            "Slider_WaterShallowG" => water.shallow_color[1] = t,
            "Slider_WaterShallowB" => water.shallow_color[2] = t,
            "Slider_WaterDeepR" => water.deep_color[0] = t,
            "Slider_WaterDeepG" => water.deep_color[1] = t,
            "Slider_WaterDeepB" => water.deep_color[2] = t,
            "Slider_WaterDepthFade" => water.depth_fade_distance = 0.05 + t * 49.95,
            "Slider_WaterWaveSpeed" => water.wave_speed = t * 10.0,
            "Slider_WaterWaveScale" => water.wave_scale = 0.05 + t * 9.95,
            "Slider_WaterWaveAmp" => water.wave_amplitude = t * 2.0,
            "Slider_WaterNormalStr" => water.normal_strength = t * 3.0,
            "Slider_WaterRefract" => water.refraction_strength = t * 0.25,
            "Slider_WaterFresnel" => water.fresnel_power = 0.5 + t * 11.5,
            "Slider_WaterRoughness" => water.specular_roughness = 0.02 + t * 0.98,
            "Slider_WaterFoamDepth" => water.foam_depth = t * 5.0,
            "Slider_WaterFoamR" => water.foam_color[0] = t,
            "Slider_WaterFoamG" => water.foam_color[1] = t,
            "Slider_WaterFoamB" => water.foam_color[2] = t,
            "Slider_WaterSizeX" => water.plane_size[0] = 0.5 + t * 199.5,
            "Slider_WaterSizeZ" => water.plane_size[1] = 0.5 + t * 199.5,
            "Slider_WaterSubdiv" => water.subdivisions = (2.0 + t * 126.0).round() as u32,
            _ => return false,
        }
        set_water(state, app, entity, Some(water), "Edit Water Surface 3D");
        return true;
    }
    let Some(mut sway) = app.world.get::<FoliageSway3D>(entity).copied() else { return false; };
    match name {
        "Slider_SwayBend" => sway.bend_amplitude = t * 2.0,
        "Slider_SwayFlutter" => sway.flutter_amplitude = t,
        "Slider_SwayPivotY" => sway.height_pivot_y = -10.0 + t * 20.0,
        "Slider_SwayPhase" => sway.phase_offset = -10.0 + t * 20.0,
        _ => return false,
    }
    set_foliage_sway(state, app, entity, Some(sway), "Edit Foliage Sway 3D");
    true
}
