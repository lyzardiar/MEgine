//! Inspector UI, menus, commands, sliders, and Undo/Redo transactions for Wave 13
//! multiplayer components: `NetworkObject3D` and `NetworkTransform3D`.

use crate::insp_widgets::{checkbox_row, component_header, section_body, slider_row};
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex, submenu};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform};
use me_render::MeshRenderer;
use me_scene::{
    NetworkAuthority, NetworkObject3D, NetworkTransform3D, NetworkWorld3D, SceneOp,
    TransactionBatch,
};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree};

pub(crate) const CREATE_NET_OBJECT: &str = "CreateNetObjectBtn";
pub(crate) const ADD_NET_OBJECT: &str = "AddComp_NetworkObject3D";
pub(crate) const ADD_NET_TRANSFORM: &str = "AddComp_NetworkTransform3D";

pub(crate) fn menu_kind(id: &str) -> Option<&'static str> {
    (id == CREATE_NET_OBJECT).then_some("network_object")
}

pub(crate) fn is_spawn_kind(kind: &str) -> bool {
    kind == "network_object"
}

pub(crate) fn creation_entries(playing: bool) -> Vec<MenuEntry> {
    let hint = if playing { "Read-only while playing" } else { "" };
    vec![item_ex(CREATE_NET_OBJECT, Some(ic::GLOBE), "Networked Object", hint, !playing, false)]
}

pub(crate) fn networking_component_menu(
    app: &App,
    state: &EditorState,
    target: Option<Entity>,
    enabled: bool,
) -> MenuEntry {
    let locked = target.is_some_and(|e| state.locked_entities.contains(&e.to_bits()));
    let can_add = enabled && target.is_some() && !state.is_playing && !locked;
    let entry = |id: &str, label: &str, present: bool| {
        let hint = if present {
            "Already added"
        } else if locked {
            "GameObject is locked"
        } else {
            ""
        };
        item_ex(id, Some(ic::GLOBE), label, hint, can_add && !present, false)
    };
    submenu(
        "comp-net",
        Some(ic::GLOBE),
        "Networking",
        vec![
            entry(
                ADD_NET_OBJECT,
                "Network Object 3D",
                target.is_some_and(|e| app.world.get::<NetworkObject3D>(e).is_some()),
            ),
            entry(
                ADD_NET_TRANSFORM,
                "Network Transform 3D",
                target.is_some_and(|e| app.world.get::<NetworkTransform3D>(e).is_some()),
            ),
        ],
    )
}

pub(crate) fn create_entity(
    _kind: &str,
    state: &mut EditorState,
    app: &mut App,
    parent: Option<Entity>,
) {
    if state.is_playing || !state.can_create_under(app, parent) {
        return;
    }
    let pos = if parent.is_some() { Vec3::ZERO } else { state.cam_target };
    let local = LocalTransform::from_translation(pos);
    let Some(op) = crate::scene_ops::create::plan(app, parent, "Networked Object", local, |e| {
        e.insert((
            MeshRenderer {
                mesh_id: 0,
                base_color: [0.24, 0.72, 0.88, 1.0],
                metallic: 0.25,
                roughness: 0.35,
                ..Default::default()
            },
            NetworkObject3D::default(),
            NetworkTransform3D::default(),
        ));
    }) else {
        return;
    };
    state.commit_creation(
        app,
        TransactionBatch {
            label: "Create Networked Object".into(),
            ops: vec![op],
        },
    );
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

pub(crate) fn build(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    parent: UiNodeId,
    entity: Entity,
) {
    if let Some(obj) = app.world.get::<NetworkObject3D>(entity) {
        build_net_object(tree, app, state, parent, obj);
    }
    if let Some(tf) = app.world.get::<NetworkTransform3D>(entity) {
        build_net_transform(tree, state, parent, tf);
    }
}

fn build_net_object(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    parent: UiNodeId,
    obj: &NetworkObject3D,
) {
    let open = !state.canvas_fields_folded.contains("Fold_NetworkObject3D");
    component_header(
        tree,
        state,
        parent,
        "Fold_NetworkObject3D",
        Some((ic::GLOBE, pk::ACCENT)),
        "Network Object 3D",
        open,
        None,
    );
    if !open {
        return;
    }
    let sec = section_body(tree, "InspW13NetObjBody");
    tree.add_child(parent, sec);

    checkbox_row(tree, sec, "W13NetObjEnabled", "Enabled", obj.enabled);

    let id_row = kit::row(tree, "W13NetObjIdRow", 22.0, 6.0, [0.0; 2]);
    let id_text = if obj.net_id == 0 {
        "Net ID: Auto (0)".to_owned()
    } else {
        format!("Net ID: {}", obj.net_id)
    };
    let id_lbl = kit::text_grow(tree, "W13NetObjIdLbl", &id_text, 11.0, pk::TEXT, FontKind::Mono);
    let auto_btn = kit::text_btn(tree, state, "W13NetObjAutoId", None, "Auto", false, 20.0, true, obj.net_id == 0, pk::MUTED);
    tree.add_child(id_row, id_lbl);
    tree.add_child(id_row, auto_btn);
    tree.add_child(sec, id_row);

    let peer_row = kit::row(tree, "W13NetObjPeerRow", 22.0, 4.0, [0.0; 2]);
    let peer_lbl = kit::text_grow(
        tree,
        "W13NetObjPeerLbl",
        &format!("Owner Peer: {}", obj.owner_peer),
        11.0,
        pk::TEXT,
        FontKind::Mono,
    );
    let dec_btn = kit::text_btn(tree, state, "W13NetObjPeerDec", None, "-", false, 20.0, true, false, pk::TEXT);
    let inc_btn = kit::text_btn(tree, state, "W13NetObjPeerInc", None, "+", false, 20.0, true, false, pk::TEXT);
    tree.add_child(peer_row, peer_lbl);
    tree.add_child(peer_row, dec_btn);
    tree.add_child(peer_row, inc_btn);
    tree.add_child(sec, peer_row);

    let auth_row = kit::row(tree, "W13NetObjAuthRow", 24.0, 4.0, [0.0; 2]);
    let srv_btn = compact_btn(
        tree,
        state,
        "W13NetObjAuthServer",
        "Server Authority",
        obj.authority == NetworkAuthority::Server,
        pk::ACCENT,
    );
    let own_btn = compact_btn(
        tree,
        state,
        "W13NetObjAuthOwner",
        "Owner Authority",
        obj.authority == NetworkAuthority::Owner,
        pk::WARN,
    );
    tree.add_child(auth_row, srv_btn);
    tree.add_child(auth_row, own_btn);
    tree.add_child(sec, auth_row);

    slider_row(tree, sec, "Slider_W13NetObjSyncInterval", "Sync Interval (s)", obj.sync_interval_secs, 0.01, 1.0);
    checkbox_row(tree, sec, "W13NetObjReplicateProps", "Replicate Props", obj.replicate_props);

    if let Some(net) = app.world.get_resource::<NetworkWorld3D>() {
        let st = net.status();
        let line = format!(
            "Runtime: {} | conn={} | peer={} | rtt={:.1}ms | tick={}",
            st.role, st.connected, st.peer_id, st.rtt_ms, st.server_tick
        );
        let color = if st.connected { pk::OK } else { pk::MUTED };
        let rt_lbl = kit::text(tree, "W13NetObjRuntimeStatus", &line, 10.5, color, FontKind::Mono, None);
        tree.add_child(sec, rt_lbl);
    }

    let rm_btn = kit::text_btn(tree, state, "Remove_NetworkObject3D", None, "Remove Network Object 3D", false, 22.0, true, false, pk::ERR);
    tree.add_child(sec, rm_btn);
}

fn build_net_transform(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    tf: &NetworkTransform3D,
) {
    let open = !state.canvas_fields_folded.contains("Fold_NetworkTransform3D");
    component_header(
        tree,
        state,
        parent,
        "Fold_NetworkTransform3D",
        Some((ic::GLOBE, pk::IC_PHYSICS)),
        "Network Transform 3D",
        open,
        None,
    );
    if !open {
        return;
    }
    let sec = section_body(tree, "InspW13NetTfBody");
    tree.add_child(parent, sec);

    checkbox_row(tree, sec, "W13NetTfEnabled", "Enabled", tf.enabled);
    checkbox_row(tree, sec, "W13NetTfSyncPos", "Sync Position", tf.sync_position);
    checkbox_row(tree, sec, "W13NetTfSyncRot", "Sync Rotation", tf.sync_rotation);
    checkbox_row(tree, sec, "W13NetTfSyncScale", "Sync Scale", tf.sync_scale);
    checkbox_row(tree, sec, "W13NetTfInterpolate", "Interpolate", tf.interpolate);
    slider_row(tree, sec, "Slider_W13NetTfInterpDelay", "Interp Delay (s)", tf.interpolation_delay_secs, 0.0, 0.5);
    checkbox_row(tree, sec, "W13NetTfPredictOwner", "Predict Owner", tf.predict_owner);
    slider_row(tree, sec, "Slider_W13NetTfReconThresh", "Reconcile Thresh", tf.reconciliation_threshold, 0.0, 1.0);

    let rm_btn = kit::text_btn(tree, state, "Remove_NetworkTransform3D", None, "Remove Network Transform 3D", false, 22.0, true, false, pk::ERR);
    tree.add_child(sec, rm_btn);
}

fn set_obj(state: &mut EditorState, app: &mut App, entity: Entity, val: Option<NetworkObject3D>, label: &str) {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) {
        return;
    }
    state.commit_tx(
        app,
        TransactionBatch {
            label: label.into(),
            ops: vec![SceneOp::SetNetworkObject3D {
                entity_bits: entity.to_bits(),
                value: val.map(Box::new),
            }],
        },
    );
}

fn edit_obj(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, f: impl FnOnce(&mut NetworkObject3D)) {
    let Some(mut cur) = app.world.get::<NetworkObject3D>(entity).cloned() else { return };
    f(&mut cur);
    set_obj(state, app, entity, Some(cur), label);
}

fn set_tf(state: &mut EditorState, app: &mut App, entity: Entity, val: Option<NetworkTransform3D>, label: &str) {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) {
        return;
    }
    state.commit_tx(
        app,
        TransactionBatch {
            label: label.into(),
            ops: vec![SceneOp::SetNetworkTransform3D {
                entity_bits: entity.to_bits(),
                value: val.map(Box::new),
            }],
        },
    );
}

fn edit_tf(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, f: impl FnOnce(&mut NetworkTransform3D)) {
    let Some(mut cur) = app.world.get::<NetworkTransform3D>(entity).cloned() else { return };
    f(&mut cur);
    set_tf(state, app, entity, Some(cur), label);
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(fold_id) = match name {
        "Fold_NetworkObject3D" => Some("Fold_NetworkObject3D"),
        "Fold_NetworkTransform3D" => Some("Fold_NetworkTransform3D"),
        _ => None,
    } {
        if !state.canvas_fields_folded.remove(fold_id) {
            state.canvas_fields_folded.insert(fold_id);
        }
        return true;
    }
    if !matches!(name, ADD_NET_OBJECT | ADD_NET_TRANSFORM | "Remove_NetworkObject3D" | "Remove_NetworkTransform3D")
        && !name.starts_with("W13Net")
    {
        return false;
    }
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    match name {
        ADD_NET_OBJECT => {
            if app.world.get::<NetworkObject3D>(entity).is_none() {
                set_obj(state, app, entity, Some(NetworkObject3D::default()), "Add Network Object 3D");
            }
            state.close_menus();
        }
        ADD_NET_TRANSFORM => {
            if app.world.get::<NetworkTransform3D>(entity).is_none() {
                set_tf(state, app, entity, Some(NetworkTransform3D::default()), "Add Network Transform 3D");
            }
            state.close_menus();
        }
        "Remove_NetworkObject3D" => set_obj(state, app, entity, None, "Remove Network Object 3D"),
        "Remove_NetworkTransform3D" => set_tf(state, app, entity, None, "Remove Network Transform 3D"),

        "W13NetObjEnabled" => edit_obj(state, app, entity, "Toggle Network Object", |v| v.enabled = !v.enabled),
        "W13NetObjAutoId" => edit_obj(state, app, entity, "Reset Net ID to Auto", |v| v.net_id = 0),
        "W13NetObjPeerDec" => edit_obj(state, app, entity, "Decrement Owner Peer", |v| v.owner_peer = v.owner_peer.saturating_sub(1)),
        "W13NetObjPeerInc" => edit_obj(state, app, entity, "Increment Owner Peer", |v| v.owner_peer = v.owner_peer.saturating_add(1)),
        "W13NetObjAuthServer" => edit_obj(state, app, entity, "Set Server Authority", |v| v.authority = NetworkAuthority::Server),
        "W13NetObjAuthOwner" => edit_obj(state, app, entity, "Set Owner Authority", |v| v.authority = NetworkAuthority::Owner),
        "W13NetObjReplicateProps" => edit_obj(state, app, entity, "Toggle Replicate Props", |v| v.replicate_props = !v.replicate_props),

        "W13NetTfEnabled" => edit_tf(state, app, entity, "Toggle Network Transform", |v| v.enabled = !v.enabled),
        "W13NetTfSyncPos" => edit_tf(state, app, entity, "Toggle Sync Position", |v| v.sync_position = !v.sync_position),
        "W13NetTfSyncRot" => edit_tf(state, app, entity, "Toggle Sync Rotation", |v| v.sync_rotation = !v.sync_rotation),
        "W13NetTfSyncScale" => edit_tf(state, app, entity, "Toggle Sync Scale", |v| v.sync_scale = !v.sync_scale),
        "W13NetTfInterpolate" => edit_tf(state, app, entity, "Toggle Interpolate", |v| v.interpolate = !v.interpolate),
        "W13NetTfPredictOwner" => edit_tf(state, app, entity, "Toggle Predict Owner", |v| v.predict_owner = !v.predict_owner),
        _ => return false,
    }
    true
}

pub(crate) fn slider(name: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("Slider_W13Net") {
        return false;
    }
    if !t.is_finite() {
        return true;
    }
    let t = t.clamp(0.0, 1.0);
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    match name {
        "Slider_W13NetObjSyncInterval" => {
            edit_obj(state, app, entity, "Edit Sync Interval", |v| v.sync_interval_secs = 0.01 + t * 0.99);
        }
        "Slider_W13NetTfInterpDelay" => {
            edit_tf(state, app, entity, "Edit Interp Delay", |v| v.interpolation_delay_secs = t * 0.5);
        }
        "Slider_W13NetTfReconThresh" => {
            edit_tf(state, app, entity, "Edit Reconciliation Threshold", |v| v.reconciliation_threshold = t);
        }
        _ => return false,
    }
    true
}
