//! Navigation authoring commands and viewport integration.
pub(crate) mod areas;
mod fields;
pub(crate) mod link;
mod viewport;
pub(crate) use fields::{begin_scrub, finish_field, finish_scrub, is_field, key, scrub_motion};
pub(crate) use viewport::{overlays, pick, visible};

use crate::{nav_panel::Tab, state::{EditorState, FocusPanel}};
use crate::inspector_panel::prefab::prefab_ops;
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, WorldTransform};
use me_nav::{NavBakeError, NavBakeSettings3D};
use me_render::SceneRenderer;
use me_scene::{NavAgent3D, NavAreaFilter3D, NavMeshObstacle3D, NavMeshRegistry3D, NavMeshSurface3D, NavPathResult3D, SceneStatic};
use me_scene::transaction::{CanvasComponentEdit, CanvasSpawn, SceneOp, TransactionBatch};
use std::{cell::{Cell, RefCell}, time::{Duration, Instant}};

pub(crate) struct State {
    pub(crate) link: link::State,
    pub tab: Tab,
    pub enabled: bool,
    pub start: Vec3,
    pub goal: Vec3,
    pub options: me_scene::NavQueryOptions3D,
    pub area_id: u8,
    pub area_filter: NavAreaFilter3D,
    pub area_open: bool,
    pub mesh: bool,
    pub islands: bool,
    pub path: bool,
    pub error: Option<String>,
    pub error_field: Option<String>,
    pub field_owner: Option<Entity>,
    pub surface: Option<Entity>,
    pub surface_picker: bool,
    pub(crate) settings: RefCell<crate::modal_windows::nav_settings_ui::Draft>,
    pub scroll: f32,
    pub scroll_max: Cell<f32>,
    pub focus_order: RefCell<Vec<String>>,
    pub object_geometry: Option<(Entity, usize, usize)>,
    scrub: Option<(f32, f32)>,
    estimates: Vec<(Entity, NavGridEstimate)>,
    next_estimate: Option<Instant>,
}

impl Default for State {
    fn default() -> Self {
        Self { link: Default::default(), tab: Tab::Bake, enabled: false, start: -Vec3::X * 4.0, goal: Vec3::X * 4.0, options: Default::default(), area_id: 0, area_filter: Default::default(), area_open: false,
            mesh: true, islands: false, path: true, error: None, error_field: None, field_owner: None, surface: None,
            surface_picker: false, settings: RefCell::default(), scroll: 0.0, scroll_max: Cell::default(), focus_order: RefCell::default(), object_geometry: None, scrub: None, estimates: Vec::new(), next_estimate: None }
    }
}

pub(crate) fn preview_result(app: &App, state: &EditorState) -> NavPathResult3D {
    let nav = &state.nav;
    app.world.get_resource::<NavMeshRegistry3D>().map_or_else(me_scene::unavailable_path, |registry| {
        registry.find_path_filtered(nav.start, nav.goal, nav.options, &nav.area_filter)
    })
}

pub(crate) fn start_polygon_area(app: &App, state: &EditorState) -> Option<(u32, u8)> {
    let mesh = app.world.get_resource::<NavMeshRegistry3D>()?.loaded_mesh.as_ref()?;
    let hit = mesh.project_point(state.nav.start, state.nav.options.query_extents)?;
    Some((hit.poly_id, mesh.polygon_area(hit.poly_id)?))
}

impl State {
    pub(crate) fn reset_document(&mut self) {
        let settings = std::mem::take(&mut self.settings);
        let defaults = Self::default();
        *self = Self { tab: self.tab, mesh: self.mesh, islands: self.islands, path: self.path, settings, ..defaults };
    }
}

#[derive(Clone, Copy)]
pub(crate) struct NavGridEstimate {
    pub dims: [u32; 3],
    pub min_cell_size: f32,
    pub min_cell_height: f32,
}

impl NavGridEstimate {
    fn from_bounds(settings: NavBakeSettings3D, bounds: ([f32; 3], [f32; 3])) -> Self {
        let step = [settings.cell_size, settings.cell_height, settings.cell_size];
        let spans = std::array::from_fn::<_, 3, _>(|axis| f64::from(bounds.1[axis]) - f64::from(bounds.0[axis]));
        let dims = std::array::from_fn(|axis| (spans[axis] / f64::from(step[axis]) - 1e-6).ceil().max(1.0) as u32);
        Self { dims, min_cell_size: (spans[0].max(spans[2]) / 2048.0) as f32, min_cell_height: (spans[1] / 2048.0) as f32 }
    }

    pub(crate) fn exceeds_limit(self) -> bool { self.dims.into_iter().any(|size| size > 2048) }
}

pub(crate) fn estimate(app: &App, state: &EditorState, entity: Entity) -> Option<NavGridEstimate> {
    let settings = app.world.get::<NavMeshSurface3D>(entity)?.settings.sanitize().0;
    settings.world_bounds_override.map(|bounds| NavGridEstimate::from_bounds(settings, bounds))
        .or_else(|| state.nav.estimates.iter().find(|(owner, _)| *owner == entity).map(|(_, estimate)| *estimate))
}

pub(crate) fn refresh_estimates(app: &mut App, state: &mut EditorState, renderer: &SceneRenderer) {
    if state.is_playing || !(state.dock.is_tab_active("ai_navigation") || state.selected.is_some_and(|e| app.world.get::<NavMeshSurface3D>(e).is_some())) { return; }
    let now = Instant::now();
    if state.nav.next_estimate.is_some_and(|next| now < next) { return; }
    state.nav.next_estimate = Some(now + Duration::from_millis(300));
    state.nav.estimates.clear();
    crate::nav_panel::refresh_object(app, state, renderer);
    let current = surface(app, state);
    for owner in current.into_iter().chain(state.selected.filter(|selected| Some(*selected) != current)) {
        let Some(component) = app.world.get::<NavMeshSurface3D>(owner) else { continue; };
        let settings = component.settings.sanitize().0;
        if settings.world_bounds_override.is_some() { continue; }
        let geometry = me_scene::collect_static_nav_geometry_3d(&mut app.world, settings, |id| renderer.cpu_mesh(id));
        let bounds = geometry.triangles.iter().flatten().fold(None, |bounds, point| {
            let (mut min, mut max): ([f32; 3], [f32; 3]) = bounds.unwrap_or((*point, *point));
            for axis in 0..3 { min[axis] = min[axis].min(point[axis]); max[axis] = max[axis].max(point[axis]); }
            Some((min, max))
        });
        if let Some(bounds) = bounds { state.nav.estimates.push((owner, NavGridEstimate::from_bounds(settings, bounds))); }
    }
}

pub(crate) fn surface(app: &App, state: &EditorState) -> Option<Entity> {
    state.nav.surface.filter(|&e| app.world.get::<NavMeshSurface3D>(e).is_some())
        .or_else(|| app.world.get_resource::<NavMeshRegistry3D>()?.active_surface.filter(|&e| app.world.get::<NavMeshSurface3D>(e).is_some()))
        .or_else(|| state.selected.filter(|&e| app.world.get::<NavMeshSurface3D>(e).is_some()))
        .or_else(|| app.world.iter_entities().find(|e| e.contains::<NavMeshSurface3D>()).map(|e| e.id()))
}

pub(crate) fn component_menu(app: &App, state: &EditorState, target: Option<Entity>) -> crate::menu_engine::MenuEntry {
    use crate::menu_engine::{item_ex, submenu};
    let entry = |id, label, exists| {
        let reason = match target {
            None => "Select an object",
            Some(_) if exists => "Already added",
            Some(owner) => surface_remove_reason(state, app, owner),
        };
        item_ex(id, None, label, reason, reason.is_empty(), false)
    };
    let link_reason = link::add_reason(state, app, target);
    submenu("comp-ai", None, "AI", vec![
        entry("NavAddSurfaceBtn", "NavMesh Surface 3D", target.is_some_and(|e| app.world.get::<NavMeshSurface3D>(e).is_some())),
        entry("NavAddAgentBtn", "NavMesh Agent 3D", target.is_some_and(|e| app.world.get::<NavAgent3D>(e).is_some())),
        entry("NavAddObstacleBtn", "NavMesh Obstacle 3D", target.is_some_and(|e| app.world.get::<NavMeshObstacle3D>(e).is_some())),
        item_ex("NavAddLinkBtn", None, "NavMesh Link 3D", link_reason, link_reason.is_empty(), false),
    ])
}

pub(crate) fn edit_surface(state: &mut EditorState, app: &mut App, entity: Entity, surface: NavMeshSurface3D, label: &str) {
    let _ = set_surface(state, app, entity, Some(surface), label);
}

pub(crate) fn surface_editable(state: &EditorState, app: &App, owner: Entity) -> bool {
    !state.is_playing && !state.locked_entities.contains(&owner.to_bits())
        && app.world.get::<me_ecs::LocalTransform>(owner).is_some()
        && app.world.get::<me_scene::TransientSceneEntity>(owner).is_none()
}

pub(crate) fn surface_remove_reason(state: &EditorState, app: &App, owner: Entity) -> &'static str {
    if state.is_playing { "Read-only while playing" }
    else if !surface_editable(state, app, owner) { "Object is locked" }
    else if prefab_ops::child_locked(app, owner) { "Prefab component is locked" }
    else { "" }
}

pub(crate) fn set_surface(state: &mut EditorState, app: &mut App, entity: Entity, surface: Option<NavMeshSurface3D>, label: &str) -> Result<(), &'static str> {
    let current = app.world.get::<NavMeshSurface3D>(entity);
    if !surface_editable(state, app, entity) { return Err("Navigation surface is read-only"); }
    if current == surface.as_ref() { return Ok(()); }
    if current.is_some() != surface.is_some() {
        let reason = surface_remove_reason(state, app, entity);
        if !reason.is_empty() { return Err(reason); }
    }
    let op = SceneOp::SetNavMeshSurface3D { entity_bits: entity.to_bits(), surface };
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }).ok_or("Could not update the navigation surface")?;
    state.nav.next_estimate = None;
    me_scene::rebind_navmesh_editor_surface_3d(&mut app.world);
    Ok(())
}

fn commit(state: &mut EditorState, app: &mut App, label: &str, op: SceneOp) {
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] });
    state.nav.next_estimate = None;
}

pub(crate) fn bake(state: &mut EditorState, app: &mut App, entity: Entity, renderer: Option<&SceneRenderer>) -> Result<(), String> {
    let binding = app.world.get::<NavMeshSurface3D>(entity).cloned().ok_or("Select a navigation surface")?;
    fields::validate(binding.settings).map_err(|(_, error)| error)?;
    if state.is_playing {
        if !can_repair_in_play(state, app, entity) { return Err("Read-only while playing".into()); }
        let (snapshot, ids) = state.play_restore.edit_snapshot.as_ref().ok_or("Missing authored scene snapshot")?;
        let id = *ids.get(&entity.to_bits()).ok_or("Missing authored navigation surface")?;
        return me_scene::navigation::repair_scene_navmesh_3d(&mut app.world, &state.project_root, &snapshot.to_scene_asset(), id, &binding,
            |mesh| renderer.and_then(|renderer| renderer.cpu_mesh(mesh)));
    }
    if !surface_editable(state, app, entity) { return Err("Navigation surface is read-only".into()); }
    if !app.world.contains_resource::<me_scene::transaction::TransactionLog>() { return Err("Navigation bake requires scene history".into()); }
    let cooked = |id| renderer.and_then(|r| r.cpu_mesh(id));
    let (guid, path) = me_scene::navigation::bake_scene_navmesh_revision_3d(&mut app.world, &state.project_root, scene_name(state), entity, cooked)
        .map_err(|error| match error {
            me_scene::BakeSceneNavMeshError::Bake(NavBakeError::VoxelGridAxisExceeded { .. }) => format!("VoxelGridAxisExceeded: {error}"),
            _ => error.to_string(),
        })?;
    if binding.asset_guid != Some(guid) || binding.asset_path != path {
        let surface = NavMeshSurface3D { asset_guid: Some(guid), asset_path: path, ..binding };
        let result = set_surface(state, app, entity, Some(surface), "Bind baked NavMesh");
        state.refresh_assets();
        result?;
    }
    me_scene::refresh_navmesh_editor_3d(&mut app.world, &state.project_root, cooked);
    state.nav.next_estimate = None;
    Ok(())
}

fn scene_name(state: &EditorState) -> &str {
    let name = state.active_scene_path.as_deref().and_then(|p| p.file_name()).and_then(|name| name.to_str()).unwrap_or("Untitled");
    name.split(".mscene").next().unwrap_or(name)
}

pub(crate) fn can_repair_in_play(state: &EditorState, app: &App, entity: Entity) -> bool {
    use me_scene::NavMeshAssetStatus3D::*;
    state.is_playing && state.play_restore.edit_snapshot.as_ref().is_some_and(|(_, ids)| ids.contains_key(&entity.to_bits()))
        && app.world.get::<NavMeshSurface3D>(entity).is_some_and(|surface| {
            surface.asset_guid.is_some() && !surface.asset_path.is_empty()
                && app.world.get_resource::<NavMeshRegistry3D>().is_some_and(|registry| registry.slot_active_surface(surface.agent_type_id) == Some(entity)
                    && matches!(registry.slot_status(surface.agent_type_id), MissingAsset | CorruptNavMesh | UnsupportedVersion))
        })
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&SceneRenderer>) -> bool {
    if id == "Win_Navigation" {
        state.open_dock_panel("ai_navigation", "Navigation", &["inspector", "lighting"]);
        state.nav.mesh = true;
        state.close_menus();
        return true;
    }
    if crate::modal_windows::nav_settings_ui::command(id, state) { return true; }
    let (name, owner) = fields::owner(id, state, app);
    if link::command(id, name, owner, state, app) { return true; }
    match name {
        "Fold_NavSurface3D" | "Fold_NavAgent3D" | "Fold_NavObstacle3D" => {
            let fold = match name { "Fold_NavSurface3D" => "Fold_NavSurface3D", "Fold_NavAgent3D" => "Fold_NavAgent3D", _ => "Fold_NavObstacle3D" };
            if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        }
        "NavTab_Bake" | "NavTab_Object" | "NavTab_PathPreview" => {
            state.nav.tab = match name { "NavTab_Object" => Tab::Object, "NavTab_PathPreview" => Tab::PathPreview, _ => Tab::Bake };
            state.nav.scroll = 0.0; state.nav.next_estimate = None;
        }
        "NavOverlayMeshToggle" => state.nav.mesh = !state.nav.mesh,
        "NavOverlayIslandsToggle" => state.nav.islands = !state.nav.islands,
        "NavOverlayPathToggle" => state.nav.path = !state.nav.path,
        "NavPreviewEnableToggle" => { if !state.is_playing { state.nav.enabled = !state.nav.enabled; } }
        "NavPreviewAllowPartialToggle" | "NavEnablePartialBtn" => { if !state.is_playing { state.nav.options.allow_partial = !state.nav.options.allow_partial; } }
        "NavPreviewAreaToggle" => state.nav.area_open = !state.nav.area_open,
        "NavPreviewAreaInclude" => {
            let mask = state.nav.area_filter.area_mask() ^ (1 << state.nav.area_id);
            state.nav.area_filter.set_area_mask(mask);
        }
        "NavPreviewAreaReset" => {
            state.nav.area_filter = NavAreaFilter3D::default();
            if state.nav.error_field.as_deref().is_some_and(|field| field.starts_with("NavPreviewArea")) {
                state.nav.error = None;
                state.nav.error_field = None;
            }
        }
        "NavPreviewAreaMarkStart" => {
            if !state.is_playing {
                let marked = start_polygon_area(app, state).is_some_and(|(poly, _)| me_scene::set_navmesh_polygon_area_3d(&mut app.world, poly, state.nav.area_id));
                state.nav.error = (!marked).then(|| "Place Start on the loaded NavMesh to mark its polygon.".into());
                state.nav.error_field = (!marked).then(|| name.into());
            }
        }
        "NavPreviewAreaSave" | "NavPreviewAreaRevert" => areas::command(name, state, app, renderer),
        "NavPreviewAreaApplyAgent" => {
            if state.is_playing && let Some(agent) = state.selected {
                me_scene::set_nav_agent_area_filter_3d(&mut app.world, agent, state.nav.area_filter);
            }
        }
        "NavPreviewUseStart" | "NavPreviewUseGoal" => {
            if !state.is_playing && let Some(position) = state.selected.and_then(|e| app.world.get::<WorldTransform>(e)).map(WorldTransform::translation) {
                if name == "NavPreviewUseStart" { state.nav.start = position; } else { state.nav.goal = position; }
            }
        }
        "NavSurfacePicker" => state.nav.surface_picker = !state.nav.surface_picker,
        _ if name.starts_with("NavPickSurface_") => {
            state.nav.surface = name[15..].parse().ok().and_then(Entity::try_from_bits).filter(|&e| app.world.get::<NavMeshSurface3D>(e).is_some());
            state.nav.surface_picker = false;
            state.nav.next_estimate = None;
        }
        "NavSelectActiveSurfaceBtn" | "NavSelectSurfaceBtn" => {
            let target = if name == "NavSelectActiveSurfaceBtn" {
                let type_id = owner.and_then(|e| app.world.get::<NavMeshSurface3D>(e)).map_or(me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID, |s| s.agent_type_id);
                app.world.get_resource::<NavMeshRegistry3D>().and_then(|registry| registry.slot_active_surface(type_id))
            } else { owner };
            crate::state::audio::actions::select(state, app, target, FocusPanel::Hierarchy);
        }
        "NavLocateBtn" | "NavLocateDuplicateBtn" => {
            if let Some(path) = owner.and_then(|e| app.world.get::<NavMeshSurface3D>(e)).filter(|s| !s.asset_path.is_empty()).map(|s| state.project_root.join(&s.asset_path)) {
                let path = if name == "NavLocateDuplicateBtn" { me_asset::AssetMeta::sidecar_path(&path) } else { path };
                if let Some(folder) = path.parent() { state.open_folder(folder.to_owned()); }
                crate::control_actions::inspect_asset(state, path);
                state.focus_panel = FocusPanel::Project;
            }
        }
        _ if fields::begin(state, app, id) => {}
        _ => return edit_command(name, owner, state, app, renderer),
    }
    true
}

fn edit_command(name: &str, owner: Option<Entity>, state: &mut EditorState, app: &mut App, renderer: Option<&SceneRenderer>) -> bool {
    if !matches!(name, "NavAddSurfaceBtn" | "NavCreateSurfaceBtn" | "NavAddAgentBtn" | "NavAddObstacleBtn" | "NavObstacleEnabledToggle" | "NavObstacleCarveToggle" | "NavObstacleShapeBtn" | "NavObjStaticToggle" | "NavBakeBtn" | "NavSceneQuickRebakeBtn"
        | "NavClearBtn" | "NavSurfaceEnabledToggle" | "NavSurfaceAgentTypeBtn" | "NavAgentEnabledToggle" | "NavAgentAutoBrakingToggle" | "NavAgentTypeBtn" | "NavIncludeCollidersToggle" | "NavBoundsOverrideToggle" | "NavSwapBoundsBtn" | "NavApplySafeCellBtn") { return false; }
    if state.is_playing && !(name == "NavBakeBtn" && owner.is_some_and(|entity| can_repair_in_play(state, app, entity))) { return true; }
    state.nav.error = None;
    state.nav.error_field = None;
    match name {
        "NavAddSurfaceBtn" | "NavCreateSurfaceBtn" => {
            let target = (if name == "NavAddSurfaceBtn" { owner } else { state.selected }).filter(|&e| surface_remove_reason(state, app, e).is_empty()).filter(|&e| name == "NavAddSurfaceBtn"
                || app.world.get::<SceneStatic>(e).is_some_and(|flag| flag.0) && app.world.get::<me_render::MeshRenderer>(e).is_some());
            if let Some(e) = target {
                if app.world.get::<NavMeshSurface3D>(e).is_none() { edit_surface(state, app, e, NavMeshSurface3D::default(), "Add NavMesh Surface 3D"); }
            } else if name == "NavCreateSurfaceBtn" {
                let spawn = CanvasSpawn { name: "NavMeshSurface".into(), components: vec![CanvasComponentEdit::NavSurface3D(Some(NavMeshSurface3D::default()))], ..Default::default() };
                if let Some(e) = state.commit_tx(app, TransactionBatch { label: "Create NavMesh Surface 3D".into(), ops: vec![SceneOp::SpawnCanvas(vec![spawn])] }).and_then(|created| created.first().copied()) {
                    state.nav.surface = Some(e);
                    crate::state::audio::actions::select(state, app, Some(e), FocusPanel::Hierarchy);
                }
            }
            state.close_menus();
        }
        "NavAddAgentBtn" | "NavAgentEnabledToggle" | "NavAgentAutoBrakingToggle" | "NavAgentTypeBtn" => {
            if let Some(e) = owner.filter(|&e| app.world.get_entity(e).is_ok()) {
                let current = app.world.get::<NavAgent3D>(e).copied();
                let (next, label) = match (name, current) {
                    ("NavAddAgentBtn", None) if surface_remove_reason(state, app, e).is_empty() => (Some(NavAgent3D::default()), "Edit NavMesh Agent 3D"),
                    ("NavAgentEnabledToggle", Some(mut agent)) => { agent.enabled = !agent.enabled; (Some(agent), "Edit NavMesh Agent 3D") }
                    ("NavAgentAutoBrakingToggle", Some(mut agent)) => { agent.auto_braking = !agent.auto_braking; (Some(agent), "Edit NavMesh Agent 3D") }
                    ("NavAgentTypeBtn", Some(mut agent)) => {
                        let next_id = crate::modal_windows::nav_settings_ui::next_agent_type_id(state, agent.agent_type_id);
                        ((next_id != agent.agent_type_id).then(|| { agent.agent_type_id = next_id; agent }), "Change NavAgent Agent Type")
                    }
                    _ => (None, ""),
                };
                if let Some(agent) = next { crate::inspector_nav::edit_agent(state, app, e, Some(agent), label); }
            }
            if name == "NavAddAgentBtn" { state.close_menus(); }
        }
        "NavAddObstacleBtn" | "NavObstacleEnabledToggle" | "NavObstacleCarveToggle" | "NavObstacleShapeBtn" => {
            if let Some(entity) = owner.filter(|&entity| app.world.get_entity(entity).is_ok()) {
                let current = app.world.get::<NavMeshObstacle3D>(entity).copied();
                let next = match (name, current) {
                    ("NavAddObstacleBtn", None) => Some((NavMeshObstacle3D::default(), "Add NavMesh Obstacle 3D")),
                    ("NavObstacleEnabledToggle", Some(mut obstacle)) => {
                        obstacle.enabled = !obstacle.enabled;
                        Some((obstacle, "Edit NavMesh Obstacle 3D"))
                    }
                    ("NavObstacleCarveToggle", Some(mut obstacle)) => {
                        obstacle.carve = !obstacle.carve;
                        Some((obstacle, "Edit NavMesh Obstacle 3D"))
                    }
                    ("NavObstacleShapeBtn", Some(mut obstacle)) => {
                        obstacle.shape = match obstacle.shape {
                            me_scene::NavObstacleShape3D::Box => me_scene::NavObstacleShape3D::Cylinder,
                            me_scene::NavObstacleShape3D::Cylinder => me_scene::NavObstacleShape3D::Box,
                        };
                        Some((obstacle, "Edit NavMesh Obstacle 3D"))
                    }
                    _ => None,
                };
                if let Some((obstacle, label)) = next { crate::inspector_nav::edit_obstacle(state, app, entity, Some(obstacle), label); }
            }
            if name == "NavAddObstacleBtn" { state.close_menus(); }
        }
        "NavObjStaticToggle" => {
            if let Some(e) = state.selected {
                let next = !app.world.get::<SceneStatic>(e).is_some_and(|flag| flag.0);
                if !crate::prefab_input::edit(state, app, e, "is_static", &next) {
                    commit(state, app, "Set Navigation Static", crate::canvas_ops::edit_op(e, CanvasComponentEdit::Static(Some(SceneStatic(next)))));
                }
            }
        }
        _ => {
            let entity = if name == "NavSceneQuickRebakeBtn" { app.world.get_resource::<NavMeshRegistry3D>().and_then(|r| r.active_surface) } else { owner };
            if let Some(e) = entity { edit_surface_command(name, state, app, e, renderer); }
        }
    }
    true
}
fn edit_surface_command(name: &str, state: &mut EditorState, app: &mut App, e: Entity, renderer: Option<&SceneRenderer>) {
    let Some(mut surface) = app.world.get::<NavMeshSurface3D>(e).cloned() else { return; };
    let settings = &mut surface.settings;
    let label = match name {
        "NavBakeBtn" | "NavSceneQuickRebakeBtn" => { if let Err(error) = bake(state, app, e, renderer) { state.nav.error = Some(error); } return; }
        "NavClearBtn" => { surface.asset_guid = None; surface.asset_path.clear(); "Clear NavMesh binding" }
        "NavSurfaceEnabledToggle" => { surface.enabled = !surface.enabled; "Toggle NavMesh Surface 3D" }
        "NavSurfaceAgentTypeBtn" => {
            let next_id = crate::modal_windows::nav_settings_ui::next_agent_type_id(state, surface.agent_type_id);
            if next_id == surface.agent_type_id { return; }
            surface.agent_type_id = next_id;
            "Change NavMesh Surface Agent Type"
        }
        "NavIncludeCollidersToggle" => { settings.include_static_colliders = !settings.include_static_colliders; "Toggle static navigation colliders" }
        "NavBoundsOverrideToggle" => {
            settings.world_bounds_override = if settings.world_bounds_override.is_some() { None } else { Some(([-10.0, -1.0, -10.0], [10.0, 4.0, 10.0])) };
            "Toggle navigation bounds"
        }
        "NavSwapBoundsBtn" => { *settings = settings.sanitize().0; "Order navigation bounds" }
        "NavApplySafeCellBtn" => {
            let Some(grid) = estimate(app, state, e) else { return; };
            let safe = |min: f32| (min * 10000.0).ceil() * 0.0001;
            settings.cell_size = settings.cell_size.max(safe(grid.min_cell_size));
            settings.cell_height = settings.cell_height.max(safe(grid.min_cell_height));
            if settings.cell_size > 2.0 || settings.cell_height > 1.0 {
                state.nav.error = Some("Safe voxel size exceeds the authoring range. Reduce the bake bounds.".into());
                return;
            }
            "Use safe navigation voxel size"
        }
        _ => return,
    };
    edit_surface(state, app, e, surface, label);
}

#[cfg(test)]
mod agent_link_tests;
#[cfg(test)]
mod area_tests;
