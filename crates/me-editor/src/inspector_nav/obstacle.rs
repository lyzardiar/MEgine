use crate::{insp_widgets as widgets, nav_actions, nav_panel, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{NavMeshObstacle3D, SceneOp, TransactionBatch};
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};

pub(crate) fn edit(state: &mut EditorState, app: &mut App, owner: Entity, obstacle: Option<NavMeshObstacle3D>, label: &str) {
    let current = app.world.get::<NavMeshObstacle3D>(owner).copied();
    if !nav_actions::surface_editable(state, app, owner) || current == obstacle { return; }
    if current.is_some() != obstacle.is_some() && !nav_actions::surface_remove_reason(state, app, owner).is_empty() { return; }
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetNavMeshObstacle3D { entity_bits: owner.to_bits(), obstacle }] });
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(obstacle) = app.world.get::<NavMeshObstacle3D>(owner) else { return; };
    let fold = "Fold_NavObstacle3D";
    let open = !state.canvas_fields_folded.contains(fold);
    let editable = nav_actions::surface_editable(state, app, owner);
    let check = widgets::component_header_checkable(tree, state, parent, fold, &format!("NavObstacleEnabledToggle@{}", owner.to_bits()), obstacle.enabled,
        Some((ic::LAYERS, pk::IC_LIGHT)), "NavMesh Obstacle 3D", open, "CompMenu_NavObstacle3D");
    nav_panel::gate(tree, check, editable);
    if !open { return; }
    let (body, width) = super::section(tree, parent, "NavObstacleBody");
    let owner_bits = owner.to_bits();
    nav_panel::toggle(tree, state, body, &format!("NavObstacleCarveToggle@{owner_bits}"), "Carve", obstacle.carve, editable);
    let shape_label = match obstacle.shape {
        me_scene::NavObstacleShape3D::Box => "Shape · Box",
        me_scene::NavObstacleShape3D::Cylinder => "Shape · Cylinder",
    };
    nav_panel::button(tree, state, body, &format!("NavObstacleShapeBtn@{owner_bits}"), shape_label, editable, false, pk::TEXT);
    for (group, values) in [("Center", obstacle.center), ("Size", obstacle.size)] {
        for (axis, value) in ["X", "Y", "Z"].into_iter().zip(values) {
            let id = format!("NavObstacle{group}_{axis}@{}", owner.to_bits());
            nav_panel::number(tree, state, body, Some(owner), &id, &format!("Local {group} {axis} (m)"), value, width, editable);
        }
    }
    let error = state.nav.error.as_deref().filter(|_| state.nav.error_field.as_deref().is_some_and(|field| field.starts_with("NavObstacle")
        && field.rsplit_once('@').is_some_and(|(_, bits)| bits.parse::<u64>().ok() == Some(owner.to_bits()))));
    if let Some(error) = error.or((!obstacle.is_valid()).then_some("Center must be finite and size must be finite and positive.")) {
        super::wrapped_label(tree, body, "NavObstacleError::lbl", error, pk::ERR, width - 20.0);
    }
}
