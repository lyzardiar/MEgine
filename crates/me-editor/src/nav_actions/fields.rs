use super::{edit_surface, surface};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::Entity;
use me_scene::{NavAgent3D, NavBakeSettings3D, NavMeshObstacle3D, NavMeshSurface3D};
use winit::keyboard::KeyCode;

const BAKE_FIELDS: [&str; 7] = ["NavField_AgentRadius", "NavField_AgentHeight", "NavField_MaxSlope", "NavField_StepHeight", "NavField_CellSize", "NavField_CellHeight", "NavField_MinRegionArea"];
const AGENT_FIELDS: [&str; 5] = ["NavAgent_Speed", "NavAgent_Accel", "NavAgent_AngularSpeed", "NavAgent_StoppingDist", "NavAgent_BaseOffset"];
const AREA_FIELDS: [&str; 2] = ["NavPreviewAreaId", "NavPreviewAreaCost"];

pub(super) fn owner<'a>(id: &'a str, state: &EditorState, app: &App) -> (&'a str, Option<Entity>) {
    if let Some((name, bits)) = id.rsplit_once('@') { return (name, bits.parse().ok().and_then(Entity::try_from_bits)); }
    let target = if id.starts_with("NavAdd") && state.open_menu == OpenMenu::AddComponent { state.inspected_entity() }
        else if id.starts_with("NavAgent") || id.starts_with("NavObstacle") || id.starts_with("NavAdd") { state.selected } else { surface(app, state) };
    (id, target)
}

fn axis(id: &str) -> Option<(&str, usize)> {
    let (group, axis) = id.rsplit_once('_')?;
    let axis = match axis { "X" => 0, "Y" => 1, "Z" => 2, _ => return None };
    Some((group, axis))
}

fn bake_number<'a>(id: &str, settings: &'a mut NavBakeSettings3D) -> Option<&'a mut f32> {
    match id {
        "NavField_AgentRadius" => Some(&mut settings.agent_radius),
        "NavField_AgentHeight" => Some(&mut settings.agent_height),
        "NavField_MaxSlope" => Some(&mut settings.max_slope_deg),
        "NavField_StepHeight" => Some(&mut settings.max_step_height),
        "NavField_CellSize" => Some(&mut settings.cell_size),
        "NavField_CellHeight" => Some(&mut settings.cell_height),
        "NavField_MinRegionArea" => Some(&mut settings.min_region_area),
        _ => {
            let (group, axis) = axis(id)?;
            let (min, max) = settings.world_bounds_override.as_mut()?;
            match group { "NavField_BoundsMin" => Some(&mut min[axis]), "NavField_BoundsMax" => Some(&mut max[axis]), _ => None }
        }
    }
}

fn agent_number<'a>(id: &str, agent: &'a mut NavAgent3D) -> Option<&'a mut f32> {
    match id {
        "NavAgent_Speed" => Some(&mut agent.speed),
        "NavAgent_Accel" => Some(&mut agent.acceleration),
        "NavAgent_AngularSpeed" => Some(&mut agent.angular_speed_deg),
        "NavAgent_StoppingDist" => Some(&mut agent.stopping_distance),
        "NavAgent_BaseOffset" => Some(&mut agent.base_offset),
        _ => None,
    }
}

fn obstacle_number<'a>(id: &str, obstacle: &'a mut NavMeshObstacle3D) -> Option<&'a mut f32> {
    let (group, axis) = axis(id)?;
    match group {
        "NavObstacleCenter" => Some(&mut obstacle.center[axis]),
        "NavObstacleSize" => Some(&mut obstacle.size[axis]),
        _ => None,
    }
}

fn preview_number<'a>(id: &str, nav: &'a mut super::State) -> Option<&'a mut f32> {
    let (group, axis) = axis(id)?;
    match group {
        "NavPreviewStart" => Some(&mut nav.start[axis]),
        "NavPreviewGoal" => Some(&mut nav.goal[axis]),
        "NavPreviewExtents" => Some(&mut nav.options.query_extents[axis]),
        _ => None,
    }
}

pub(super) fn validate(settings: NavBakeSettings3D) -> Result<(), (&'static str, String)> {
    let values = [settings.agent_radius, settings.agent_height, settings.max_slope_deg, settings.max_step_height, settings.cell_size, settings.cell_height, settings.min_region_area];
    let ranges = [(0.05, 5.0), (0.2, 10.0), (0.0, 85.0), (0.0, settings.agent_height - 1e-4), (0.05, 2.0), (0.02, 1.0), (0.0, 10000.0)];
    for ((id, value), (min, max)) in BAKE_FIELDS.into_iter().zip(values).zip(ranges) {
        if !(min..=max).contains(&value) {
            let error = match id {
                "NavField_MaxSlope" => "Max Slope must be between 0° and 85°".into(),
                "NavField_StepHeight" => format!("Step Height must be less than Agent Height ({:.4} m)", settings.agent_height),
                _ => format!("Enter a number between {min} and {max}"),
            };
            return Err((id, error));
        }
    }
    Ok(())
}

pub(super) fn begin(state: &mut EditorState, app: &App, id: &str) -> bool {
    let (name, entity) = owner(id, state, app);
    let mut field_owner = None;
    let value = if name == "NavPreviewAreaId" { Some(f32::from(state.nav.area_id)) }
        else if name == "NavPreviewAreaCost" { state.nav.area_filter.area_cost(state.nav.area_id) }
        else if name.starts_with("NavPreview") { preview_number(name, &mut state.nav).copied() } else {
        entity.and_then(|e| {
            let value = if name.starts_with("NavAgent") {
                let mut agent = *app.world.get::<NavAgent3D>(e)?;
                agent_number(name, &mut agent).map(|v| *v)
            } else if name.starts_with("NavObstacle") {
                let mut obstacle = *app.world.get::<NavMeshObstacle3D>(e)?;
                obstacle_number(name, &mut obstacle).copied()
            } else {
                let mut settings = app.world.get::<NavMeshSurface3D>(e)?.settings;
                bake_number(name, &mut settings).map(|v| *v)
            };
            if value.is_some() { field_owner = Some(e); }
            value
        })
    };
    let Some(value) = value else { return false; };
    if state.is_playing && !AREA_FIELDS.contains(&name) || (name.starts_with("NavAgent_") || name.starts_with("NavObstacle")) && field_owner.is_some_and(|e| !super::surface_editable(state, app, e)) { return true; }
    state.nav.error = None;
    state.nav.error_field = None;
    crate::name_edit::clear(state);
    state.nav.field_owner = field_owner;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.numeric_field = Some(id.to_owned());
    state.numeric_draft = if AREA_FIELDS.contains(&name) || name.starts_with("NavAgent_") || name.starts_with("NavObstacle") { value.to_string() } else { format!("{value:.4}") };
    state.canvas_replace_draft = true;
    true
}

pub(crate) fn finish_field(state: &mut EditorState, app: &mut App, apply: bool) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || !state.numeric_field.as_deref().is_some_and(is_field) { return false; }
    let id = state.numeric_field.take().unwrap();
    state.nav.scrub = None;
    crate::name_edit::clear(state);
    let name = id.split('@').next().unwrap_or(&id);
    let entity = state.nav.field_owner.take();
    let draft = std::mem::take(&mut state.numeric_draft);
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
    if !apply || state.is_playing && !AREA_FIELDS.contains(&name) { return true; }
    if crate::modal_windows::nav_settings_ui::is_field(name) {
        let _ = crate::modal_windows::nav_settings_ui::finish_field(state, name, &draft);
        return true;
    }
    let Some(value) = draft.trim().parse::<f32>().ok().filter(|v| v.is_finite()) else {
        state.nav.error = Some("Enter a finite number".into());
        state.nav.error_field = Some(id);
        return true;
    };
    if name == "NavPreviewAreaId" {
        if (0.0..me_scene::NAV_AREA_COUNT_3D as f32).contains(&value) && value.fract() == 0.0 { state.nav.area_id = value as u8; }
        else {
            state.nav.error = Some(format!("Enter a whole area ID from 0 to {}", me_scene::NAV_AREA_COUNT_3D - 1));
            state.nav.error_field = Some(id);
        }
    } else if name == "NavPreviewAreaCost" {
        let area = state.nav.area_id;
        if !state.nav.area_filter.set_area_cost(area, value) {
            state.nav.error = Some("Enter a cost greater than zero".into());
            state.nav.error_field = Some(id);
        }
    } else if let Some(field) = preview_number(name, &mut state.nav) {
        if name.starts_with("NavPreviewExtents") && value < 0.0 {
            state.nav.error = Some("Query extents must be non-negative".into());
            state.nav.error_field = Some(id);
        } else { *field = value; }
    } else if let Some(entity) = entity {
        if name.starts_with("NavAgent") {
            if let Some(mut agent) = app.world.get::<NavAgent3D>(entity).copied() && let Some(field) = agent_number(name, &mut agent) {
                let minimum = match name { "NavAgent_BaseOffset" => f32::MIN, "NavAgent_Accel" => 0.01, _ => 0.0 };
                if name == "NavAgent_BaseOffset" && !(-100.0..=100.0).contains(&value) {
                    state.nav.error = Some("Base Offset must be between -100 and 100 m".into());
                    state.nav.error_field = Some(id);
                } else if value < minimum { state.nav.error = Some(format!("Enter a number of at least {minimum}")); state.nav.error_field = Some(id); }
                else if value != *field {
                    *field = value;
                    crate::inspector_nav::edit_agent(state, app, entity, Some(agent), "Edit NavMesh Agent 3D");
                }
            }
        } else if name.starts_with("NavObstacle") {
            if let Some(mut obstacle) = app.world.get::<NavMeshObstacle3D>(entity).copied() && let Some(field) = obstacle_number(name, &mut obstacle) {
                *field = value;
                if obstacle.is_valid() { crate::inspector_nav::edit_obstacle(state, app, entity, Some(obstacle), "Edit NavMesh Obstacle 3D"); }
                else {
                    state.nav.error = Some("Center must be finite and size must be finite and positive.".into());
                    state.nav.error_field = Some(id);
                }
            }
        } else if let Some(mut surface) = app.world.get::<NavMeshSurface3D>(entity).cloned() && let Some(field) = bake_number(name, &mut surface.settings) {
            *field = value;
            if let Err((field, message)) = validate(surface.settings) {
                state.nav.error = Some(message);
                state.nav.error_field = Some(id.split_once('@').map_or_else(|| field.to_owned(), |(_, bits)| format!("{field}@{bits}")));
            } else { edit_surface(state, app, entity, surface, "Edit NavMesh Bake Settings"); }
        }
    }
    true
}

pub(crate) fn is_field(id: &str) -> bool {
    let base = id.split('@').next().unwrap_or(id);
    crate::modal_windows::nav_settings_ui::is_field(base) || BAKE_FIELDS.contains(&base) || AGENT_FIELDS.contains(&base) || AREA_FIELDS.contains(&base) || axis(base).is_some_and(|(group, _)| {
        matches!(group, "NavField_BoundsMin" | "NavField_BoundsMax" | "NavPreviewStart" | "NavPreviewGoal" | "NavPreviewExtents" | "NavObstacleCenter" | "NavObstacleSize")
    })
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: KeyCode, shift: bool) -> bool {
    let field = state.numeric_field.as_deref().filter(|id| state.focused_input == FocusedInput::InspectorCanvas && is_field(id));
    let is_settings = field.is_some_and(crate::modal_windows::nav_settings_ui::is_field);
    match code {
        KeyCode::Escape => finish_field(state, app, false),
        KeyCode::Tab if is_settings => {
            let target = field.and_then(|id| crate::modal_windows::nav_settings_ui::next_field(id, shift));
            finish_field(state, app, true);
            if let Some(target) = target { crate::modal_windows::nav_settings_ui::begin_field(state, target); }
            true
        }
        KeyCode::Tab if field.is_some() => {
            let order = state.nav.focus_order.borrow();
            let target = order.iter().position(|id| Some(id.as_str()) == field).and_then(|index| {
                let next = if shift { (index + order.len() - 1) % order.len() } else { (index + 1) % order.len() };
                order.get(next).cloned()
            });
            drop(order);
            finish_field(state, app, true);
            if let Some(target) = target { begin(state, app, &target); }
            true
        }
        KeyCode::KeyQ | KeyCode::KeyW | KeyCode::KeyE | KeyCode::KeyR | KeyCode::KeyT | KeyCode::KeyF | KeyCode::Delete => field.is_some() && !is_settings,
        _ => false,
    }
}

pub(crate) fn begin_scrub(state: &mut EditorState, app: &App, id: &str, x: f32) -> bool {
    let Some(field) = id.strip_prefix("NavScrub_") else { return false; };
    if state.is_playing || !begin(state, app, field) || state.numeric_field.as_deref() != Some(field) { return false; }
    let value = state.numeric_draft.parse().unwrap_or_default();
    state.nav.scrub = Some((x, value));
    true
}

pub(crate) fn scrub_motion(state: &mut EditorState, x: f32, fine: bool) -> bool {
    let Some((origin, initial)) = state.nav.scrub else { return false; };
    let field = state.numeric_field.as_deref().unwrap_or_default().split('@').next().unwrap_or_default();
    let step = if field == "NavAgent_AngularSpeed" { 1.0 } else { 0.02 };
    let limit = match field {
        "NavAgent_Accel" => 0.01,
        "NavAgent_BaseOffset" => f32::MIN,
        _ if field.starts_with("NavObstacleCenter") => f32::MIN,
        _ if field.starts_with("NavObstacleSize") => initial.min(0.01).max(f32::MIN_POSITIVE),
        _ => 0.0,
    };
    let value = initial + (x - origin) * step * if fine { 0.1 } else { 1.0 };
    let value = if field == "NavAgent_BaseOffset" { value.clamp(-100.0, 100.0) } else { value.max(limit) };
    state.numeric_draft = value.to_string();
    true
}

pub(crate) fn finish_scrub(state: &mut EditorState, app: &mut App, x: f32, fine: bool) -> bool {
    scrub_motion(state, x, fine) && finish_field(state, app, true)
}
