use crate::{canvas_binding_ui::wrapped_label, insp_widgets as widgets, kit, nav_panel, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{NavAgent3D, NavAgentRuntime3D, NavMeshSurface3D};
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};
mod link;
mod obstacle;
pub(crate) use obstacle::edit as edit_obstacle;

pub(crate) fn edit_agent(state: &mut EditorState, app: &mut App, owner: Entity, agent: Option<NavAgent3D>, label: &str) {
    let current = app.world.get::<NavAgent3D>(owner).copied();
    if !crate::nav_actions::surface_editable(state, app, owner) || current == agent { return; }
    if current.is_some() != agent.is_some() && !crate::nav_actions::surface_remove_reason(state, app, owner).is_empty() { return; }
    use me_scene::transaction::{SceneOp, TransactionBatch};
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetNavAgent3D { entity_bits: owner.to_bits(), agent }] });
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    link::build(tree, app, state, parent, owner);
    obstacle::build(tree, app, state, parent, owner);
    let editable = crate::nav_actions::surface_editable(state, app, owner);
    let id = |base: &str| format!("{base}@{}", owner.to_bits());
    if let Some(surface) = app.world.get::<NavMeshSurface3D>(owner) {
        let fold = "Fold_NavSurface3D";
        let open = !state.canvas_fields_folded.contains(fold);
        let check = widgets::component_header_checkable(tree, state, parent, fold, &id("NavSurfaceEnabledToggle"), surface.enabled,
            Some((ic::LAYERS, pk::IC_LIGHT)), "NavMesh Surface 3D", open, "CompMenu_NavSurface3D");
        nav_panel::gate(tree, check, crate::nav_actions::surface_editable(state, app, owner));
        if open {
            let (body, width) = section(tree, parent, "Fold_NavSurface3DBody");
            nav_panel::build_surface(tree, app, state, body, owner, width, true);
        }
    }
    let Some(agent) = app.world.get::<NavAgent3D>(owner) else { return; };
    let fold = "Fold_NavAgent3D";
    let open = !state.canvas_fields_folded.contains(fold);
    let check = widgets::component_header_checkable(tree, state, parent, fold, &id("NavAgentEnabledToggle"), agent.enabled,
        Some((ic::LAYERS, pk::IC_LIGHT)), "NavMesh Agent 3D", open, "CompMenu_NavAgent3D");
    nav_panel::gate(tree, check, editable);
    if !open { return; }
    let (body, width) = section(tree, parent, "Fold_NavAgent3DBody");
    let type_label = crate::modal_windows::nav_settings_ui::agent_type_label(state, agent.agent_type_id);
    nav_panel::button(tree, state, body, &id("NavAgentTypeBtn"), &format!("Agent Type: {type_label}"), editable, false, pk::HI);
    for (key, title, value) in [
        ("NavAgent_Speed", "Speed (m/s)", agent.speed), ("NavAgent_Accel", "Acceleration (m/s²)", agent.acceleration),
        ("NavAgent_AngularSpeed", "Angular Speed (°/s)", agent.angular_speed_deg), ("NavAgent_StoppingDist", "Stopping Distance (m)", agent.stopping_distance),
        ("NavAgent_BaseOffset", "Base Offset (m)", agent.base_offset),
    ] { nav_panel::number(tree, state, body, Some(owner), &id(key), title, value, width, editable); }
    nav_panel::toggle(tree, state, body, &id("NavAgentAutoBrakingToggle"), "Auto Braking", agent.auto_braking, editable);
    if let Some(error) = state.nav.error.as_deref().filter(|_| state.nav.error_field.as_deref().is_some_and(|field| field.starts_with("NavAgent_") && field.rsplit_once('@').is_none_or(|(_, bits)| bits.parse::<u64>().ok() == Some(owner.to_bits())))) {
        wrapped_label(tree, body, "NavAgentError::lbl", error, pk::ERR, width - 20.0);
    }
    if state.is_playing {
        let telemetry = app.world.get::<NavAgentRuntime3D>(owner).map_or_else(|| "Agent runtime unavailable".to_owned(), |agent| {
            let path = agent.last_path_status.map_or_else(|| "—".into(), |status| format!("{status:?}"));
            let poly = agent.current_poly.map_or_else(|| "—".into(), |id| format!("#{id}"));
            let destination = agent.destination.map_or_else(|| "—".into(), |p| format!("({:.2}, {:.2}, {:.2}) m", p.x, p.y, p.z));
            format!("State · {:?}\nPath · {path}\nDestination · {destination}\nSpeed · {:.2} m/s\nRemaining · {:.2} m\nSegment · {}/{} · Poly {poly}", agent.state, agent.current_speed, agent.remaining_distance,
                (agent.current_segment + 1).min(agent.waypoints.len().saturating_sub(1)), agent.waypoints.len().saturating_sub(1))
        });
        let divider = kit::hline(tree, "NavAgentTelemetry::divider");
        tree.add_child(body, divider);
        wrapped_label(tree, body, "NavAgentTelemetry", &telemetry, pk::TEXT, width - 20.0);
    }
}

fn section(tree: &mut UiTree, parent: UiNodeId, name: &str) -> (UiNodeId, f32) {
    let body = widgets::section_body(tree, name);
    tree.add_child(parent, body);
    let width = widgets::inspector_available_width(tree, body);
    widgets::compact_inspector_section(tree, body, width);
    (body, width)
}
