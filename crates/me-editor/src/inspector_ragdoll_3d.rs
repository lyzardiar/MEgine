//! Inspector panel and transactional actions for the `Ragdoll3D` component.

use crate::{canvas_binding_ui::wrapped_label, insp_widgets as widgets, kit, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{
    Ragdoll3D, RagdollRuntime3D, disable_ragdoll_3d, enable_ragdoll_3d,
    transaction::{SceneOp, TransactionBatch},
};
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};

pub(crate) const FOLD: &str = "Fold_Ragdoll3D";

pub(crate) fn is_attachment(name: &str) -> bool {
    name == "AddComp_Ragdoll3D"
}

fn edit(state: &mut EditorState, app: &mut App, owner: Entity, next: Option<Ragdoll3D>, label: &str) {
    if state.is_playing || state.is_paused || state.locked_entities.contains(&owner.to_bits()) {
        return;
    }
    let current = app.world.get::<Ragdoll3D>(owner);
    if current == next.as_ref() {
        return;
    }
    state.commit_tx(
        app,
        TransactionBatch {
            label: label.into(),
            ops: vec![SceneOp::SetRagdoll3D {
                entity_bits: owner.to_bits(),
                ragdoll: next.map(Box::new),
            }],
        },
    );
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == "AddComp_Ragdoll3D" {
        let Some(owner) = state.selected.or_else(|| state.inspected_entity()) else {
            return true;
        };
        if app.world.get::<Ragdoll3D>(owner).is_none() {
            edit(state, app, owner, Some(Ragdoll3D::default()), "Add Ragdoll 3D");
        }
        return true;
    }
    let Some(base) = name.strip_prefix("Ragdoll3d") else {
        return false;
    };
    let Some(owner) = state.inspected_entity() else {
        return true;
    };
    let action = base.split('@').next().unwrap_or(base);
    if state.is_playing {
        match action {
            "Enable" => { enable_ragdoll_3d(&mut app.world, owner); }
            "Disable" => { disable_ragdoll_3d(&mut app.world, owner, None); }
            _ => {}
        }
        return true;
    }
    let Some(mut ragdoll) = app.world.get::<Ragdoll3D>(owner).cloned() else {
        return true;
    };
    match action {
        "EnabledToggle" => {
            ragdoll.enabled = !ragdoll.enabled;
            edit(state, app, owner, Some(ragdoll), "Toggle Ragdoll 3D");
        }
        "StartToggle" => {
            ragdoll.start_as_ragdoll = !ragdoll.start_as_ragdoll;
            edit(state, app, owner, Some(ragdoll), "Toggle Start As Ragdoll");
        }
        "MassDown" => {
            ragdoll.default_mass_per_bone = (ragdoll.default_mass_per_bone - 1.0).max(0.5);
            edit(state, app, owner, Some(ragdoll), "Edit Ragdoll Mass");
        }
        "MassUp" => {
            ragdoll.default_mass_per_bone = (ragdoll.default_mass_per_bone + 1.0).min(200.0);
            edit(state, app, owner, Some(ragdoll), "Edit Ragdoll Mass");
        }
        "ConeDown" => {
            ragdoll.cone_half_angle_deg = (ragdoll.cone_half_angle_deg - 5.0).max(0.0);
            edit(state, app, owner, Some(ragdoll), "Edit Ragdoll Cone Limit");
        }
        "ConeUp" => {
            ragdoll.cone_half_angle_deg = (ragdoll.cone_half_angle_deg + 5.0).min(180.0);
            edit(state, app, owner, Some(ragdoll), "Edit Ragdoll Cone Limit");
        }
        "TwistDown" => {
            let span = (ragdoll.twist_max_angle_deg - 5.0).max(0.0);
            ragdoll.twist_min_angle_deg = -span;
            ragdoll.twist_max_angle_deg = span;
            edit(state, app, owner, Some(ragdoll), "Edit Ragdoll Twist Limit");
        }
        "TwistUp" => {
            let span = (ragdoll.twist_max_angle_deg + 5.0).min(180.0);
            ragdoll.twist_min_angle_deg = -span;
            ragdoll.twist_max_angle_deg = span;
            edit(state, app, owner, Some(ragdoll), "Edit Ragdoll Twist Limit");
        }
        "BlendDown" => {
            ragdoll.blend_out_duration = (ragdoll.blend_out_duration - 0.05).max(0.0);
            edit(state, app, owner, Some(ragdoll), "Edit Ragdoll Blend Out");
        }
        "BlendUp" => {
            ragdoll.blend_out_duration = (ragdoll.blend_out_duration + 0.05).min(5.0);
            edit(state, app, owner, Some(ragdoll), "Edit Ragdoll Blend Out");
        }
        "Remove" => {
            edit(state, app, owner, None, "Remove Ragdoll 3D");
        }
        "Reset" => {
            edit(state, app, owner, Some(Ragdoll3D::default()), "Reset Ragdoll 3D");
        }
        _ => return false,
    }
    true
}

fn step_row(tree: &mut UiTree, state: &EditorState, body: UiNodeId, label: &str, value: &str, down_id: &str, up_id: &str, enabled: bool) {
    let row = widgets::prop_row(tree, body, label, label);
    let val = kit::text_grow(tree, &format!("{label}::val"), value, 11.0, if enabled { pk::TEXT } else { pk::MUTED }, me_ui::FontKind::Sans);
    tree.add_child(row, val);
    let color = if enabled { pk::TEXT } else { pk::DIM };
    let down = kit::text_btn(tree, state, down_id, None, "-", false, 20.0, false, false, color);
    let up = kit::text_btn(tree, state, up_id, None, "+", false, 20.0, false, false, color);
    tree.add_child(row, down);
    tree.add_child(row, up);
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(ragdoll) = app.world.get::<Ragdoll3D>(owner) else {
        return;
    };
    let editable = !state.is_playing && !state.is_paused && !state.locked_entities.contains(&owner.to_bits());
    let open = !state.canvas_fields_folded.contains(FOLD);
    let id = |base: &str| format!("{base}@{}", owner.to_bits());
    widgets::component_header_checkable(
        tree,
        state,
        parent,
        FOLD,
        &id("Ragdoll3dEnabledToggle"),
        ragdoll.enabled,
        Some((ic::PACKAGE, pk::IC_LIGHT)),
        "Ragdoll 3D",
        open,
        "CompMenu_Ragdoll3D",
    );
    if !open {
        return;
    }
    let body = widgets::section_body(tree, "Fold_Ragdoll3DBody");
    tree.add_child(parent, body);
    let width = widgets::inspector_available_width(tree, body);
    widgets::compact_inspector_section(tree, body, width);

    widgets::checkbox_row(tree, body, &id("Ragdoll3dStartToggle"), "Start As Ragdoll", ragdoll.start_as_ragdoll);
    step_row(tree, state, body, "Mass / Bone (kg)", &format!("{:.1}", ragdoll.default_mass_per_bone), &id("Ragdoll3dMassDown"), &id("Ragdoll3dMassUp"), editable);
    step_row(tree, state, body, "Cone Limit (deg)", &format!("{:.0}", ragdoll.cone_half_angle_deg), &id("Ragdoll3dConeDown"), &id("Ragdoll3dConeUp"), editable);
    step_row(tree, state, body, "Twist Range (deg)", &format!("{:.0}..{:.0}", ragdoll.twist_min_angle_deg, ragdoll.twist_max_angle_deg), &id("Ragdoll3dTwistDown"), &id("Ragdoll3dTwistUp"), editable);
    step_row(tree, state, body, "Blend Out (s)", &format!("{:.2}", ragdoll.blend_out_duration), &id("Ragdoll3dBlendDown"), &id("Ragdoll3dBlendUp"), editable);

    if state.is_playing {
        let divider = kit::hline(tree, "Ragdoll3dTelemetry::divider");
        tree.add_child(body, divider);
        let text = app.world.get::<RagdollRuntime3D>(owner).map_or_else(
            || "Ragdoll runtime inactive".to_owned(),
            |rt| format!("Mode · {:?}\nBodies · {}\nJoints · {}", rt.mode, rt.body_count, rt.joint_count),
        );
        wrapped_label(tree, body, "Ragdoll3dTelemetry", &text, pk::TEXT, (width - 20.0).max(80.0));
        let row = kit::row(tree, "Ragdoll3dPlayRow", 24.0, 6.0, [4.0, 8.0]);
        let enable_btn = kit::text_btn(tree, state, &id("Ragdoll3dEnable"), None, "Enable", false, 20.0, false, false, pk::TEXT);
        let disable_btn = kit::text_btn(tree, state, &id("Ragdoll3dDisable"), None, "Disable", false, 20.0, false, false, pk::TEXT);
        tree.add_child(row, enable_btn);
        tree.add_child(row, disable_btn);
        tree.add_child(body, row);
    } else if editable {
        let row = kit::row(tree, "Ragdoll3dEditRow", 24.0, 6.0, [4.0, 8.0]);
        let reset_btn = kit::text_btn(tree, state, &id("Ragdoll3dReset"), None, "Reset", false, 20.0, false, false, pk::TEXT);
        let remove_btn = kit::text_btn(tree, state, &id("Ragdoll3dRemove"), None, "Remove", false, 20.0, false, false, pk::TEXT);
        tree.add_child(row, reset_btn);
        tree.add_child(row, remove_btn);
        tree.add_child(body, row);
    }
}
