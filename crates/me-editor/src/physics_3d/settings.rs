use super::{actions::{self, Field, PRESETS}, inspector::Form};
use crate::state::{CompKind, EditorState, FocusPanel, OpenMenu};
use crate::theme_ext::pk;
use crate::kit;
use me_app::App;
use me_ecs::Entity;
use me_physics::{Collider3D, PhysicsWorld3D, RigidBody3D};
use me_scene::SceneOp;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree};

pub(crate) fn build_settings(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, width: f32) {
    let form = Form { app, state, entity: None, width };
    let title = kit::text(tree, "SetPhys3d::hdr", "Physics 3D (Rapier)", 13.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(parent, title);
    if state.is_playing { form.mode(tree, parent); }
    form.number(tree, parent, Field::Gravity, "Gravity (m/s²)");
    for (row, entries) in PRESETS.chunks(if width < 260.0 { 1 } else if width < 300.0 { 2 } else { 3 }).enumerate() {
        let buttons = kit::row(tree, format!("SetPhys3d::presets{row}"), 26.0, 5.0, [0.0; 2]);
        for &(id, title, _) in entries {
            let button = form.button(tree, buttons, id, title, true);
            tree.set_style(button, UiStyle { flex_grow: 1.0, width: Some(0.0), ..tree.get(button).unwrap().style });
        }
        tree.add_child(parent, buttons);
    }
    let info = if state.is_playing {
        let (bodies, colliders, triggers, joints) = app.world.get_resource::<PhysicsWorld3D>().map_or((0, 0, 0, 0), |runtime| {
            (runtime.rigid_body_set.len(), runtime.collider_set.len(), runtime.collider_set.iter().filter(|(_, collider)| collider.is_sensor()).count(), runtime.joint_count())
        });
        format!("Runtime · {bodies} rigid bodies · {colliders} colliders ({triggers} triggers) · {joints} active joints")
    } else { "Saved with active scene · Runtime counts available in Play".into() };
    form.message(tree, parent, "SetPhys3d::info", &info, pk::MUTED);
}

pub(super) fn entity_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let context = matches!(name, "CompCtx_Remove" | "CompCtx_Reset")
        .then_some(state.context_comp).flatten().filter(|kind| matches!(kind, CompKind::RigidBody | CompKind::Collider));
    if !(actions::focusable(name, false) || name.starts_with("Btn_Phys3dFallback_") || context.is_some() || name.starts_with("RbKind_") || name.starts_with("ColShape_")
        || matches!(name, "AddComp_RigidBody" | "AddComp_BoxCollider3D" | "AddComp_SphereCollider3D" | "AddComp_CapsuleCollider3D")) { return false; }
    if state.is_playing || state.is_paused { return true; }
    let entity = if actions::is_attachment(name) && state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    if name.starts_with("Btn_Phys3dFallback_") {
        let entity = if name.ends_with("Input_Phys3dGravX") { None } else { entity };
        if let Some(op) = actions::fallback_edit(name, app, entity) { actions::commit(state, app, "Repair Physics 3D Value", op); }
        return true;
    }
    let Some(entity) = entity else { return true; };
    let body = app.world.get::<RigidBody3D>(entity).copied();
    let collider = app.world.get::<Collider3D>(entity).copied();
    if name.starts_with("Btn_Col3dMaterial") {
        if collider.is_some() { super::material::command(name, state, app, entity); }
        return true;
    }
    if name.starts_with("Btn_Col3dCombine") {
        super::material::combine_command(name, state, app, entity);
        return true;
    }
    if name == "CompCtx_Reset" && context == Some(CompKind::Collider) && collider.is_some()
        && !state.locked_entities.contains(&entity.to_bits())
    {
        let entity_bits = entity.to_bits();
        let mut ops = Vec::with_capacity(3);
        if app.world.get::<me_physics::ColliderMaterial3D>(entity).is_some() {
            ops.push(SceneOp::SetColliderMaterial3D { entity_bits, material: None });
        }
        if app.world.get::<me_physics::PhysicsCombine3D>(entity).is_some() {
            ops.push(SceneOp::SetPhysicsCombine3D { entity_bits, combine: None });
        }
        if !ops.is_empty() {
            ops.push(SceneOp::SetCollider3D { entity_bits, collider: Some(Collider3D::default()) });
            state.commit_tx(app, me_scene::TransactionBatch { label: "Reset Collider 3D".into(), ops });
            return true;
        }
    }
    let menu = match name {
        "RbKindPickBtn" if body.is_some_and(|rb| rb.enabled) => Some(OpenMenu::BodyKindPick),
        "ColShapePickBtn" if collider.is_some_and(|col| col.enabled) => Some(OpenMenu::ColliderShapePick),
        "CompMenu_RigidBody" if body.is_some() => { crate::inspector_actions::components::set_context(state, CompKind::RigidBody); Some(OpenMenu::CompContext) }
        "CompMenu_Collider" if collider.is_some() => { crate::inspector_actions::components::set_context(state, CompKind::Collider); Some(OpenMenu::CompContext) }
        _ => None,
    };
    if let Some(menu) = menu {
        if matches!(menu, OpenMenu::BodyKindPick | OpenMenu::ColliderShapePick) {
            if state.open_menu == menu {
                state.close_menus();
            } else {
                let anchor = if menu == OpenMenu::BodyKindPick { "RbKindPickBtn" } else { "ColShapePickBtn" };
                crate::inspector_actions::components::bind_named_menu(state, menu, anchor);
            }
            return true;
        }
        if matches!(name, "CompMenu_RigidBody" | "CompMenu_Collider") {
            let bounds = state.physics_3d_ui.tab_order.borrow();
            if let Some((_, rect)) = bounds.1.iter().find(|(id, _)| id == name) { state.context_pos = [rect.x, rect.y + rect.height]; }
        }
        state.open_menu = if state.open_menu == menu { OpenMenu::None } else { menu };
        return true;
    }
    if name == "Btn_Phys3dSelectScaledAncestor" {
        if let Some(ancestor) = scaled_ancestor(app, entity) { state.select_entity(Some(ancestor), app); state.focus_panel = FocusPanel::Inspector; }
        return true;
    }
    if state.locked_entities.contains(&entity.to_bits()) { return true; }
    let raw_layer = super::raw_layer(&app.world, entity);
    let op = match name {
        "Btn_Phys3dClampLayer31" if raw_layer > 31 => Some(SceneOp::SetSceneLayer { entity_bits: entity.to_bits(), layer: 31 }),
        "Btn_Phys3dReciprocateMask" if raw_layer < 32 => {
            let mut conflicts = super::mask_popover::conflicts(app, entity, collider.filter(|col| col.enabled).map_or(0, |col| col.collision_mask));
            conflicts.next().and_then(|layer| me_scene::transaction::reciprocate_collision_mask_3d(&mut app.world, entity, layer).ok())
        }
        "Btn_Col3dMaskResetAll" if collider.is_some_and(|col| col.enabled && col.collision_mask != u32::MAX) =>
            Some(SceneOp::SetCollisionMasks3D { updates: vec![(entity.to_bits(), u32::MAX)] }),
        _ if context == Some(CompKind::RigidBody) => actions::body_edit(name, entity, body),
        _ if context == Some(CompKind::Collider) => actions::collider_edit(name, entity, collider),
        _ => actions::body_edit(name, entity, body).or_else(|| actions::collider_edit(name, entity, collider)),
    };
    if let Some(op) = op {
        actions::commit(state, app, "Edit Physics 3D Component", op);
        if name == "AddComp_RigidBody" { state.fold_rigidbody = false; }
        if name.ends_with("Collider3D") { state.fold_collider = false; }
    }
    true
}

pub(super) fn scaled_ancestor(app: &App, entity: Entity) -> Option<Entity> {
    me_physics::degenerate_scale_ancestor_3d(&app.world, entity)
}
