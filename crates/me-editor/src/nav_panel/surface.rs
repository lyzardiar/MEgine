use super::{button, number, toggle, vector, wrapped_label};
use crate::{kit, nav_actions, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{NavMeshAssetStatus3D, NavMeshRegistry3D, NavMeshSurface3D, SceneName};
use me_ui::{UiNodeId, UiTree};
use std::collections::BTreeMap;

pub(super) fn bake_tab(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, w: f32) {
    let Some(entity) = nav_actions::surface(app, state) else {
        wrapped_label(tree, body, "NavEmpty::lbl", "No NavMesh Surface 3D in this scene", pk::MUTED, w - 20.0);
        button(tree, state, body, "NavCreateSurfaceBtn", "+ Create NavMesh Surface", !state.is_playing, false, pk::HI);
        return;
    };
    let registry = app.world.get_resource::<NavMeshRegistry3D>();
    let selected_type_id = app.world.get::<NavMeshSurface3D>(entity).map_or(me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID, |s| s.agent_type_id);
    let active = registry.and_then(|r| r.slot_active_surface(selected_type_id));
    let surface_count = app.world.iter_entities().filter(|e| {
        e.get::<NavMeshSurface3D>().is_some_and(|s| s.enabled && s.agent_type_id == selected_type_id)
            && hierarchy_active(&app.world, e.id())
    }).count();
    let multi_surface = registry.is_some_and(|r| r.has_multiple_surfaces(selected_type_id)) || surface_count > 1;
    let caption = |e| app.world.get::<SceneName>(e).map_or("NavMesh Surface", |name| name.0.as_str());
    let title = format!("{} {}", caption(entity), if Some(entity) == active { "· Active ▾" } else { "▾" });
    button(tree, state, body, "NavSurfacePicker", &title, true, state.nav.surface_picker, pk::HI);
    if state.nav.surface_picker {
        for candidate in app.world.iter_entities().filter(|e| e.contains::<NavMeshSurface3D>()) {
            let e = candidate.id();
            button(tree, state, body, &format!("NavPickSurface_{}", e.to_bits()), caption(e), true, e == entity, pk::TEXT);
        }
    }
    button(tree, state, body, "NavSelectSurfaceBtn", "Select Surface", true, false, pk::TEXT);
    if multi_surface {
        wrapped_label(tree, body, "NavMultiSurfaceWarn", "MultipleActiveSurfaces · the first surface in Hierarchy order serves queries", pk::WARN, w - 20.0);
        button(tree, state, body, "NavSelectActiveSurfaceBtn", "Select Active Surface", active.is_some(), false, pk::WARN);
    }
    build_surface(tree, app, state, body, entity, w, false);
}

pub(crate) fn hierarchy_active(world: &World, mut entity: Entity) -> bool {
    for _ in 0..world.entities().len() {
        if world.get::<me_scene::SceneActive>(entity).is_some_and(|flag| !flag.0) { return false; }
        let Some(parent) = world.get::<me_ecs::ParentEntity>(entity) else { return true; };
        entity = parent.0;
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_surface(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, w: f32, inspector: bool) {
    let Some(surface) = app.world.get::<NavMeshSurface3D>(entity) else { return; };
    let id = |base: &str| if inspector { format!("{base}@{}", entity.to_bits()) } else { base.to_owned() };
    let owner = Some(entity);
    let editable = nav_actions::surface_editable(state, app, entity);
    let registry = app.world.get_resource::<NavMeshRegistry3D>().filter(|r| r.slot_active_surface(surface.agent_type_id) == owner);
    let (text, color, bake) = status(surface, registry);
    wrapped_label(tree, body, &id("NavStatusBanner"), &text, color, w - 20.0);
    if surface.asset_guid.is_some() || !surface.asset_path.is_empty() {
        let guid = surface.asset_guid.map(|guid| guid.to_string()).unwrap_or_default();
        wrapped_label(tree, body, &id("NavAsset::lbl"), &format!("{}\nGUID {} · rev #{}", surface.asset_path, guid.chars().take(8).collect::<String>(), registry.map_or(0, |r| r.slot_revision(surface.agent_type_id))), pk::MUTED, w - 20.0);
        button(tree, state, body, &id("NavLocateBtn"), "Locate", !surface.asset_path.is_empty(), false, pk::TEXT);
        if registry.and_then(|r| r.slot_diagnostic(surface.agent_type_id)).is_some_and(|reason| reason.contains("duplicate")) {
            button(tree, state, body, &id("NavLocateDuplicateBtn"), "Locate Duplicate .meta", true, false, pk::ERR);
        }
    }
    if !inspector { toggle(tree, state, body, &id("NavSurfaceEnabledToggle"), "Surface Enabled", surface.enabled, editable); }
    let type_label = crate::modal_windows::nav_settings_ui::agent_type_label(state, surface.agent_type_id);
    button(tree, state, body, &id("NavSurfaceAgentTypeBtn"), &format!("Agent Type: {type_label}"), editable, false, pk::HI);
    let s = surface.settings;
    wrapped_label(tree, body, &id("NavBody::lbl"), "Agent Body & Traversal", pk::HI, w - 20.0);
    for (key, label, value) in [
        ("NavField_AgentRadius", "Agent Radius (m)", s.agent_radius), ("NavField_AgentHeight", "Agent Height (m)", s.agent_height),
        ("NavField_MaxSlope", "Max Slope (°)", s.max_slope_deg), ("NavField_StepHeight", "Step Height (m)", s.max_step_height),
    ] { number(tree, state, body, owner, &id(key), label, value, w, editable); }
    wrapped_label(tree, body, &id("NavVoxels::lbl"), "Voxelization & Regions", pk::HI, w - 20.0);
    for (key, label, value) in [
        ("NavField_CellSize", "Cell Size (m)", s.cell_size), ("NavField_CellHeight", "Cell Height (m)", s.cell_height),
        ("NavField_MinRegionArea", "Min Region Area (m²)", s.min_region_area),
    ] { number(tree, state, body, owner, &id(key), label, value, w, editable); }

    let derived = s.sanitize().0;
    let ratio = |a: f32, b: f64| (f64::from(a) / b - 1e-6).ceil();
    let radius = ratio(derived.agent_radius, f64::from(derived.cell_size));
    let low = 2.0 * radius * f64::from(derived.cell_size);
    let high = low + 2.0 * f64::from(derived.cell_size);
    let minimum_layers = ratio(derived.agent_height, f64::from(derived.cell_height));
    let region_cells = ratio(derived.min_region_area, f64::from(derived.cell_size).powi(2));
    let grid = nav_actions::estimate(app, state, entity);
    let dims = grid.map_or_else(|| "— voxels".into(), |grid| format!("{} × {} × {} voxels", grid.dims[0], grid.dims[1], grid.dims[2]));
    wrapped_label(tree, body, &id("NavVoxelEstimate::lbl"), &format!("{dims} · limit 2048/axis · {minimum_layers:.0} height layers · {region_cells:.0} region cells"), pk::MUTED, w - 20.0);
    wrapped_label(tree, body, &id("NavCorridorHint::lbl"), &format!("Corridor · < {low:.2} m blocked · ≥ {high:.2} m guaranteed"), pk::MUTED, w - 20.0);
    if let Some(grid) = grid.filter(|grid| grid.exceeds_limit()) {
        wrapped_label(tree, body, &id("NavVoxelLimitBanner"), &format!("✖ VoxelGridAxisExceeded · {dims} · Cell Size ≥ {:.4} m, Cell Height ≥ {:.4} m", grid.min_cell_size, grid.min_cell_height), pk::ERR, w - 20.0);
        button(tree, state, body, &id("NavApplySafeCellBtn"), "Use Safe Voxel Size", editable, false, pk::WARN);
    }

    toggle(tree, state, body, &id("NavIncludeCollidersToggle"), "Include Static Colliders", s.include_static_colliders, editable);
    toggle(tree, state, body, &id("NavBoundsOverrideToggle"), "Override World Bounds", s.world_bounds_override.is_some(), editable);
    if let Some((min, max)) = s.world_bounds_override {
        for (key, title, values) in [("NavField_BoundsMin", "Min XYZ", min), ("NavField_BoundsMax", "Max XYZ", max)] {
            vector(tree, state, body, owner, key, title, values, w, editable, inspector);
        }
        if min.into_iter().zip(max).any(|(low, high)| low > high) {
            wrapped_label(tree, body, &id("NavBoundsWarning::lbl"), "Min > Max on an axis · swapped for bake", pk::WARN, w - 20.0);
            button(tree, state, body, &id("NavSwapBoundsBtn"), "Swap Min/Max", editable, false, pk::WARN);
        }
    }
    if let Some(error) = &state.nav.error {
        wrapped_label(tree, body, &id("NavBakeError::lbl"), error, pk::ERR, w - 20.0);
    }
    let actions = if w < 280.0 { body } else {
        let row = kit::row(tree, id("NavBakeActions"), 26.0, 5.0, [0.0, 0.0]);
        tree.add_child(body, row);
        row
    };
    let bound = surface.asset_guid.is_some() || !surface.asset_path.is_empty();
    button(tree, state, actions, &id("NavClearBtn"), "Clear", editable && bound, false, pk::TEXT);
    let repair = nav_actions::can_repair_in_play(state, app, entity);
    let can_bake = editable && !grid.is_some_and(|grid| grid.exceeds_limit()) || repair;
    button(tree, state, actions, &id("NavBakeBtn"), if repair { "Repair (Keep GUID)" } else { bake }, can_bake, false, color);
}

fn status(surface: &NavMeshSurface3D, registry: Option<&NavMeshRegistry3D>) -> (String, [f32; 4], &'static str) {
    let Some(registry) = registry else {
        let bound = surface.asset_guid.is_some() || !surface.asset_path.is_empty();
        return if bound { ("○ Assigned · surface inactive".into(), pk::MUTED, "Rebake") } else { ("○ No NavMesh baked".into(), pk::MUTED, "Bake") };
    };
    let type_id = surface.agent_type_id;
    let diagnostic = registry.slot_diagnostic(type_id).unwrap_or_default();
    match registry.slot_status(type_id) {
        NavMeshAssetStatus3D::Unassigned => ("○ No NavMesh baked".into(), pk::MUTED, "Bake"),
        NavMeshAssetStatus3D::Ready => {
            let Some(mesh) = registry.effective_mesh_for(type_id) else { return ("○ No NavMesh baked".into(), pk::MUTED, "Bake"); };
            let mut areas = BTreeMap::<u32, f32>::new();
            for poly in mesh.polygons() {
                *areas.entry(poly.island_id).or_default() += poly.area_m2;
            }
            let areas = areas.values().map(|area| format!("{area:.2}")).collect::<Vec<_>>().join(" / ");
            (format!("● Ready · {} verts · {} polys · {} islands · rev #{}\n{} m²", mesh.vertices().len(), mesh.polygons().len(), mesh.baked().island_count, registry.slot_revision(type_id), areas), pk::OK, "Rebake")
        }
        NavMeshAssetStatus3D::StaleGeometry => ("⚠ Baked NavMesh is out of date · static geometry or bake settings changed".into(), pk::WARN, "Rebake Now"),
        NavMeshAssetStatus3D::MissingAsset => (format!("✖ MissingAsset · {}", surface.asset_path), pk::ERR, "Bake New Asset"),
        NavMeshAssetStatus3D::CorruptNavMesh => (format!("✖ CorruptNavMesh · {diagnostic}"), pk::ERR, "Bake New Asset"),
        NavMeshAssetStatus3D::UnsupportedVersion => (format!("✖ UnsupportedVersion · {diagnostic}"), pk::ERR, "Bake New Asset"),
    }
}
