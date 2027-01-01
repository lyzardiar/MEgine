//! Inspector UI and TransactionLog actions for Wave 11 3D components:
//! `Terrain3D` (with live 3D brush tool controls) and `BakedLightmap3D`.

use crate::controls::terrain_brush::{self, BrushToolKind};
use crate::insp_widgets::{checkbox_row, component_header, section_body, slider_row};
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{BakedLightmap3D, TERRAIN_LAYER_COUNT, Terrain3D, TerrainBrushMode};
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree};

pub(crate) const ADD_TERRAIN: &str = "AddComp_Terrain3D";
pub(crate) const ADD_LIGHTMAP: &str = "AddComp_BakedLightmap3D";
pub(crate) const CREATE_TERRAIN: &str = "CreateTerrainBtn";

pub(crate) fn set_terrain(
    state: &mut EditorState,
    app: &mut App,
    entity: Entity,
    terrain: Option<Terrain3D>,
    label: &str,
) -> bool {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) {
        return false;
    }
    let committed = state
        .commit_tx(
            app,
            TransactionBatch {
                label: label.into(),
                ops: vec![SceneOp::SetTerrain3D {
                    entity_bits: entity.to_bits(),
                    value: terrain.map(Box::new),
                }],
            },
        )
        .is_some();
    if committed {
        me_scene::terrain_runtime::sync_terrain_colliders(&mut app.world);
    }
    committed
}

pub(crate) fn set_lightmap(
    state: &mut EditorState,
    app: &mut App,
    entity: Entity,
    lightmap: Option<BakedLightmap3D>,
    label: &str,
) -> bool {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) {
        return false;
    }
    state
        .commit_tx(
            app,
            TransactionBatch {
                label: label.into(),
                ops: vec![SceneOp::SetBakedLightmap3D {
                    entity_bits: entity.to_bits(),
                    value: lightmap,
                }],
            },
        )
        .is_some()
}

/// Creates a new `"Terrain"` GameObject with rolling hills, 4-layer auto-splat, and synced collider.
pub(crate) fn create_terrain_entity(state: &mut EditorState, app: &mut App, parent: Option<Entity>) {
    if state.is_playing || !state.can_create_under(app, parent) {
        return;
    }
    let context = state.open_menu == OpenMenu::SceneContext && parent.is_none();
    let position = if parent.is_some() {
        Vec3::ZERO
    } else if context && let Some(point) = state.scene_context_position() {
        point
    } else if context && let Some(point) = state.scene_ctx_front {
        point
    } else {
        Vec3::ZERO
    };
    if context {
        state.clear_scene_context();
    }
    let mut terrain = Terrain3D::default();
    terrain.generate_rolling_hills(6.0, 42);
    let local = LocalTransform::from_trs(position, Quat::IDENTITY, Vec3::ONE);
    let Some(op) = crate::scene_ops::create::plan(app, parent, "Terrain", local, |object| {
        object.insert(terrain);
    }) else {
        return;
    };
    if state.commit_creation(
        app,
        TransactionBatch {
            label: "Create Terrain".into(),
            ops: vec![op],
        },
    ) {
        me_scene::terrain_runtime::sync_terrain_colliders(&mut app.world);
        state.focus_panel = FocusPanel::Hierarchy;
    }
}

/// `Component → Rendering` menu entries wired into `menus.rs`.
pub(crate) fn component_menu_entries(
    app: &App,
    state: &EditorState,
    target: Option<Entity>,
    enabled: bool,
) -> Vec<MenuEntry> {
    let locked = target.is_some_and(|e| state.locked_entities.contains(&e.to_bits()));
    let can_add = enabled && target.is_some() && !state.is_playing && !locked;
    let entry = |id, icon, label, present| {
        let hint = if present {
            "Already added"
        } else if locked {
            "GameObject is locked"
        } else {
            ""
        };
        item_ex(id, Some(icon), label, hint, can_add && !present, false)
    };
    vec![
        entry(
            ADD_TERRAIN,
            ic::GLOBE,
            "Terrain 3D",
            target.is_some_and(|e| app.world.get::<Terrain3D>(e).is_some()),
        ),
        entry(
            ADD_LIGHTMAP,
            ic::SUN,
            "Baked Lightmap 3D",
            target.is_some_and(|e| app.world.get::<BakedLightmap3D>(e).is_some()),
        ),
    ]
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    if let Some(terrain) = app.world.get::<Terrain3D>(entity) {
        build_terrain(tree, state, parent, terrain);
    }
    if let Some(lightmap) = app.world.get::<BakedLightmap3D>(entity) {
        build_lightmap(tree, state, parent, lightmap);
    }
}

fn compact_btn(
    tree: &mut UiTree,
    state: &EditorState,
    id: &str,
    label: &str,
    active: bool,
    color: [f32; 4],
) -> UiNodeId {
    let btn = kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, color);
    let style = tree.get(btn).unwrap().style;
    tree.set_style(btn, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
    btn
}

fn build_terrain(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, terrain: &Terrain3D) {
    let open = !state.canvas_fields_folded.contains("Fold_Terrain3D");
    component_header(
        tree,
        state,
        parent,
        "Fold_Terrain3D",
        Some((ic::GLOBE, pk::OK)),
        "Terrain 3D",
        open,
        None,
    );
    if !open {
        return;
    }
    let sec = section_body(tree, "InspTerrain3DBody");
    tree.add_child(parent, sec);

    let verts = terrain.resolution as usize * terrain.resolution as usize;
    let stats = kit::text(
        tree,
        "Terrain3DStats",
        &format!(
            "{}×{} · {} verts · {} foliage · rev {}",
            terrain.resolution,
            terrain.resolution,
            verts,
            terrain.foliage_instances.len(),
            terrain.revision
        ),
        11.0,
        pk::MUTED,
        FontKind::Mono,
        None,
    );
    tree.add_child(sec, stats);

    checkbox_row(tree, sec, "TerrainEnabledToggle", "Enabled", terrain.enabled);
    checkbox_row(tree, sec, "TerrainCastShadowsToggle", "Cast Shadows", terrain.cast_shadows);
    checkbox_row(tree, sec, "TerrainRecvShadowsToggle", "Receive Shadows", terrain.receive_shadows);
    checkbox_row(tree, sec, "TerrainCollisionToggle", "Collision Enabled", terrain.collision_enabled);

    slider_row(tree, sec, "Slider_TerrainSizeX", "Size X", terrain.size_x, 4.0, 256.0);
    slider_row(tree, sec, "Slider_TerrainSizeZ", "Size Z", terrain.size_z, 4.0, 256.0);
    slider_row(tree, sec, "Slider_TerrainMaxH", "Max Height", terrain.max_height, 1.0, 128.0);
    slider_row(tree, sec, "Slider_TerrainLodDist", "LOD Distance", terrain.lod_distance_scale, 0.25, 8.0);
    slider_row(tree, sec, "Slider_TerrainSkirt", "Skirt Depth", terrain.skirt_depth, 0.0, 8.0);
    slider_row(tree, sec, "Slider_TerrainMaxLod", "Max LOD Depth", terrain.max_lod_depth as f32, 0.0, 5.0);

    let res_row = kit::row(tree, "TerrainResPresetsRow", 24.0, 4.0, [0.0; 2]);
    let res_lbl = kit::text(tree, "TerrainResPresetsLbl", "Res", 11.0, pk::MUTED, FontKind::Sans, Some(34.0));
    tree.add_child(res_row, res_lbl);
    for (id, label, res) in [
        ("Btn_TerrainRes33", "33", 33u32),
        ("Btn_TerrainRes65", "65", 65u32),
        ("Btn_TerrainRes129", "129", 129u32),
    ] {
        let active = terrain.resolution == res;
        let btn = compact_btn(tree, state, id, label, active, if active { pk::PINK } else { pk::TEXT });
        tree.add_child(res_row, btn);
    }
    tree.add_child(sec, res_row);

    let act_row = kit::row(tree, "TerrainActionsRow", 24.0, 4.0, [0.0; 2]);
    for (id, label, color) in [
        ("Btn_TerrainGenHills", "Generate Hills", pk::TEXT),
        ("Btn_TerrainFlatten", "Flatten", pk::TEXT),
        ("Btn_TerrainRebuildCol", "Rebuild Collider", pk::INFO),
    ] {
        let btn = compact_btn(tree, state, id, label, false, color);
        tree.add_child(act_row, btn);
    }
    tree.add_child(sec, act_row);

    build_brush_section(tree, state, sec, terrain);

    let layer_hdr = kit::text(tree, "TerrainLayersHdr", "Layers", 11.0, pk::MUTED, FontKind::SansSemibold, None);
    tree.add_child(sec, layer_hdr);
    for (i, layer) in terrain.layers.iter().enumerate() {
        let summary = kit::text(
            tree,
            &format!("TerrainLayerSummary_{i}"),
            &format!(
                "L{i} {} · R {:.2} · T {:.0}×{:.0}",
                layer.name, layer.roughness, layer.tiling[0], layer.tiling[1]
            ),
            10.5,
            pk::MUTED,
            FontKind::Mono,
            None,
        );
        tree.add_child(sec, summary);
    }

    let rem = kit::text_btn(tree, state, "Remove_Terrain3D", None, "Remove Terrain 3D", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn build_brush_section(tree: &mut UiTree, state: &EditorState, sec: UiNodeId, terrain: &Terrain3D) {
    let brush = &state.tools.terrain_brush;
    let current = brush.tool_kind();

    let hdr = kit::text(tree, "TerrainBrushHdr", "Live 3D Brush Tool", 11.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(sec, hdr);

    let rows: [&[(&str, &str, Option<BrushToolKind>)]; 2] = [
        &[
            ("TerrainBrush_Off", "Off", None),
            ("TerrainBrush_Raise", "Raise", Some(BrushToolKind::Raise)),
            ("TerrainBrush_Lower", "Lower", Some(BrushToolKind::Lower)),
            ("TerrainBrush_Smooth", "Smooth", Some(BrushToolKind::Smooth)),
        ],
        &[
            ("TerrainBrush_Flatten", "Flatten", Some(BrushToolKind::Flatten)),
            ("TerrainBrush_Splat", "Splat", Some(BrushToolKind::Splat)),
            ("TerrainBrush_Foliage", "Foliage", Some(BrushToolKind::Foliage)),
            ("TerrainBrush_EraseFoliage", "Erase Fol.", Some(BrushToolKind::EraseFoliage)),
        ],
    ];
    for (ri, entries) in rows.iter().enumerate() {
        let row = kit::row(tree, &format!("TerrainBrushModeRow_{ri}"), 24.0, 4.0, [0.0; 2]);
        for &(id, label, mode) in *entries {
            let active = current == mode;
            let btn = compact_btn(tree, state, id, label, active, if active { pk::PINK } else { pk::TEXT });
            tree.add_child(row, btn);
        }
        tree.add_child(sec, row);
    }

    slider_row(tree, sec, "Slider_TerrainBrushRadius", "Radius", brush.radius, 0.5, 32.0);
    slider_row(tree, sec, "Slider_TerrainBrushStrength", "Strength", brush.strength, 0.05, 4.0);
    slider_row(tree, sec, "Slider_TerrainBrushFalloff", "Falloff", brush.falloff, 0.0, 1.0);

    if matches!(brush.active_mode, Some(TerrainBrushMode::PaintSplat { .. })) {
        let lrow = kit::row(tree, "TerrainBrushLayerRow", 24.0, 4.0, [0.0; 2]);
        for (i, label) in ["L0 Grass", "L1 Rock", "L2 Dirt", "L3 Snow"].into_iter().enumerate() {
            let id = format!("TerrainBrushLayer_{i}");
            let active = (brush.splat_layer as usize).min(TERRAIN_LAYER_COUNT - 1) == i;
            let btn = compact_btn(tree, state, &id, label, active, if active { pk::PINK } else { pk::TEXT });
            tree.add_child(lrow, btn);
        }
        tree.add_child(sec, lrow);
    }
    if matches!(brush.active_mode, Some(TerrainBrushMode::PaintFoliage { .. })) {
        slider_row(tree, sec, "Slider_TerrainBrushDensity", "Density", brush.foliage_density, 0.05, 2.0);
        let clear = kit::text_btn(
            tree,
            state,
            "Btn_TerrainClearFoliage",
            None,
            &format!("Clear Foliage ({})", terrain.foliage_instances.len()),
            false,
            22.0,
            true,
            false,
            pk::MUTED,
        );
        tree.add_child(sec, clear);
    }
}

fn build_lightmap(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, lm: &BakedLightmap3D) {
    let open = !state.canvas_fields_folded.contains("Fold_BakedLightmap3D");
    component_header(
        tree,
        state,
        parent,
        "Fold_BakedLightmap3D",
        Some((ic::SUN, pk::IC_LIGHT)),
        "Baked Lightmap 3D",
        open,
        None,
    );
    if !open {
        return;
    }
    let sec = section_body(tree, "InspBakedLightmap3DBody");
    tree.add_child(parent, sec);

    checkbox_row(tree, sec, "LightmapEnabledToggle", "Enabled", lm.enabled);
    slider_row(tree, sec, "Slider_LightmapSlice", "Slice", lm.slice as f32, 0.0, 15.0);
    slider_row(tree, sec, "Slider_LightmapIntensity", "Intensity", lm.intensity, 0.0, 4.0);

    let mode_row = kit::row(tree, "LightmapModeRow", 24.0, 4.0, [0.0; 2]);
    for (id, label, mode) in [
        ("Btn_LightmapModeIndirect", "IndirectOnly", 0u8),
        ("Btn_LightmapModeFull", "FullBaked", 1u8),
    ] {
        let active = (lm.mode >= 1) == (mode >= 1);
        let btn = compact_btn(tree, state, id, label, active, if active { pk::PINK } else { pk::TEXT });
        tree.add_child(mode_row, btn);
    }
    tree.add_child(sec, mode_row);

    slider_row(tree, sec, "Slider_LightmapUvScaleX", "UV Scale X", lm.uv_scale[0], 0.01, 8.0);
    slider_row(tree, sec, "Slider_LightmapUvScaleY", "UV Scale Y", lm.uv_scale[1], 0.01, 8.0);
    slider_row(tree, sec, "Slider_LightmapUvOffX", "UV Offset X", lm.uv_offset[0], -4.0, 4.0);
    slider_row(tree, sec, "Slider_LightmapUvOffY", "UV Offset Y", lm.uv_offset[1], -4.0, 4.0);

    let rem = kit::text_btn(
        tree,
        state,
        "Remove_BakedLightmap3D",
        None,
        "Remove Baked Lightmap 3D",
        false,
        22.0,
        true,
        false,
        pk::MUTED,
    );
    tree.add_child(sec, rem);
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(fold) = ["Fold_Terrain3D", "Fold_BakedLightmap3D"].into_iter().find(|&f| f == name) {
        if !state.canvas_fields_folded.remove(fold) {
            state.canvas_fields_folded.insert(fold);
        }
        return true;
    }
    if name == CREATE_TERRAIN {
        let parent = if state.open_menu == OpenMenu::HierContext { state.selected } else { None };
        create_terrain_entity(state, app, parent);
        state.close_menus();
        return true;
    }
    if terrain_brush::handle_command(name, &mut state.tools.terrain_brush, Some(&mut app.world)) {
        return true;
    }
    let Some(entity) = state.inspected_entity() else {
        return matches!(
            name,
            ADD_TERRAIN | ADD_LIGHTMAP | "Remove_Terrain3D" | "Remove_BakedLightmap3D"
        );
    };
    match name {
        ADD_TERRAIN => {
            if app.world.get::<Terrain3D>(entity).is_none() {
                let mut terrain = Terrain3D::default();
                terrain.generate_rolling_hills(6.0, 42);
                set_terrain(state, app, entity, Some(terrain), "Add Terrain 3D");
            }
            state.close_menus();
        }
        ADD_LIGHTMAP => {
            if app.world.get::<BakedLightmap3D>(entity).is_none() {
                set_lightmap(state, app, entity, Some(BakedLightmap3D::default()), "Add Baked Lightmap 3D");
            }
            state.close_menus();
        }
        "Remove_Terrain3D" => {
            terrain_brush::cancel(&mut state.tools.terrain_brush, Some(&mut app.world));
            set_terrain(state, app, entity, None, "Remove Terrain 3D");
        }
        "Remove_BakedLightmap3D" => {
            set_lightmap(state, app, entity, None, "Remove Baked Lightmap 3D");
        }
        "TerrainEnabledToggle" => edit_terrain(state, app, entity, "Toggle Terrain 3D", |t| t.enabled = !t.enabled),
        "TerrainCastShadowsToggle" => edit_terrain(state, app, entity, "Toggle Terrain Shadows", |t| t.cast_shadows = !t.cast_shadows),
        "TerrainRecvShadowsToggle" => edit_terrain(state, app, entity, "Toggle Terrain Receive Shadows", |t| t.receive_shadows = !t.receive_shadows),
        "TerrainCollisionToggle" => edit_terrain(state, app, entity, "Toggle Terrain Collision", |t| t.collision_enabled = !t.collision_enabled),
        "Btn_TerrainRes33" => edit_terrain(state, app, entity, "Resize Terrain 33×33", |t| t.resize_resolution(33)),
        "Btn_TerrainRes65" => edit_terrain(state, app, entity, "Resize Terrain 65×65", |t| t.resize_resolution(65)),
        "Btn_TerrainRes129" => edit_terrain(state, app, entity, "Resize Terrain 129×129", |t| t.resize_resolution(129)),
        "Btn_TerrainGenHills" => edit_terrain(state, app, entity, "Generate Terrain Hills", |t| {
            let amp = (t.max_height * 0.35).max(2.0);
            let seed = (t.revision as u32).wrapping_add(42);
            t.generate_rolling_hills(amp, seed);
        }),
        "Btn_TerrainFlatten" => edit_terrain(state, app, entity, "Flatten Terrain", |t| {
            t.ensure_buffers();
            t.heights.fill(0.0);
            t.splat_weights.fill([255, 0, 0, 0]);
            t.bump_revision();
        }),
        "Btn_TerrainRebuildCol" => {
            let count = me_scene::terrain_runtime::sync_terrain_colliders(&mut app.world);
            state.log("INFO", format!("Rebuilt {count} terrain collider(s)"));
        }
        "Btn_TerrainClearFoliage" => edit_terrain(state, app, entity, "Clear Terrain Foliage", |t| {
            t.foliage_instances.clear();
            t.bump_revision();
        }),
        "LightmapEnabledToggle" => edit_lightmap(state, app, entity, "Toggle Baked Lightmap 3D", |l| l.enabled = !l.enabled),
        "Btn_LightmapModeIndirect" => edit_lightmap(state, app, entity, "Set Lightmap Mode IndirectOnly", |l| l.mode = 0),
        "Btn_LightmapModeFull" => edit_lightmap(state, app, entity, "Set Lightmap Mode FullBaked", |l| l.mode = 1),
        _ => return false,
    }
    true
}

fn edit_terrain(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, f: impl FnOnce(&mut Terrain3D)) {
    if let Some(mut terrain) = app.world.get::<Terrain3D>(entity).cloned() {
        f(&mut terrain);
        set_terrain(state, app, entity, Some(terrain), label);
    }
}

fn edit_lightmap(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, f: impl FnOnce(&mut BakedLightmap3D)) {
    if let Some(mut lm) = app.world.get::<BakedLightmap3D>(entity).copied() {
        f(&mut lm);
        set_lightmap(state, app, entity, Some(lm), label);
    }
}

pub(crate) fn slider(name: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("Slider_Terrain") && !name.starts_with("Slider_Lightmap") {
        return false;
    }
    if !t.is_finite() {
        return true;
    }
    let t = t.clamp(0.0, 1.0);
    if terrain_brush::handle_slider(name, t, &mut state.tools.terrain_brush) {
        return true;
    }
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    if name.starts_with("Slider_Terrain") {
        let Some(mut terrain) = app.world.get::<Terrain3D>(entity).cloned() else {
            return false;
        };
        match name {
            "Slider_TerrainSizeX" => terrain.size_x = 4.0 + t * 252.0,
            "Slider_TerrainSizeZ" => terrain.size_z = 4.0 + t * 252.0,
            "Slider_TerrainMaxH" => terrain.max_height = 1.0 + t * 127.0,
            "Slider_TerrainLodDist" => terrain.lod_distance_scale = 0.25 + t * 7.75,
            "Slider_TerrainSkirt" => terrain.skirt_depth = t * 8.0,
            "Slider_TerrainMaxLod" => terrain.max_lod_depth = (t * 5.0).round() as u32,
            _ => return false,
        }
        terrain.bump_revision();
        set_terrain(state, app, entity, Some(terrain), "Edit Terrain 3D");
        return true;
    }
    let Some(mut lm) = app.world.get::<BakedLightmap3D>(entity).copied() else {
        return false;
    };
    match name {
        "Slider_LightmapSlice" => lm.slice = (t * 15.0).round() as u32,
        "Slider_LightmapIntensity" => lm.intensity = t * 4.0,
        "Slider_LightmapUvScaleX" => lm.uv_scale[0] = 0.01 + t * 7.99,
        "Slider_LightmapUvScaleY" => lm.uv_scale[1] = 0.01 + t * 7.99,
        "Slider_LightmapUvOffX" => lm.uv_offset[0] = -4.0 + t * 8.0,
        "Slider_LightmapUvOffY" => lm.uv_offset[1] = -4.0 + t * 8.0,
        _ => return false,
    }
    set_lightmap(state, app, entity, Some(lm), "Edit Baked Lightmap 3D");
    true
}
