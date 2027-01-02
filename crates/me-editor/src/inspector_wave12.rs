//! Inspector UI builders for Wave 12 components:
//! `BehaviorTreeAgent3D`, `AiPerception3D`, `AiStimulusSource3D`, `Vehicle3D`, `Cloth3D`, `SoftBody3D`.

use crate::insp_widgets::{checkbox_row, compact_btn, component_header, section_body, slider_row_editable as slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ai::{BlackboardValue, NodeStatus};
use me_app::App;
use me_ecs::Entity;
use me_physics::{Cloth3D, ClothPinMode, SoftBody3D, SoftBodyShape, Vehicle3D, VehicleRuntime3D};
use me_scene::{
    AiPerception3D, AiPerceptionRuntime3D, AiStimulusSource3D, BehaviorTreeAgent3D,
    BehaviorTreeRuntime3D,
};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

fn format_bb_value(val: &BlackboardValue) -> String {
    match val {
        BlackboardValue::Bool(b) => b.to_string(),
        BlackboardValue::Int(i) => i.to_string(),
        BlackboardValue::Float(f) => format!("{f:.2}"),
        BlackboardValue::Vec3(v) => format!("({:.1}, {:.1}, {:.1})", v[0], v[1], v[2]),
        BlackboardValue::String(s) => format!("\"{s}\""),
        BlackboardValue::EntityId(id) => format!("#{id}"),
    }
}

fn status_badge(status: Option<NodeStatus>) -> (&'static str, [f32; 4]) {
    match status {
        Some(NodeStatus::Success) => ("OK", pk::OK),
        Some(NodeStatus::Running) => ("RUN", pk::WARN),
        Some(NodeStatus::Failure) => ("FAIL", pk::ERR),
        None => ("--", pk::MUTED),
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    if let Some(bt) = app.world.get::<BehaviorTreeAgent3D>(entity) {
        build_bt_agent(tree, state, parent, bt, app.world.get::<BehaviorTreeRuntime3D>(entity));
    }
    if let Some(perc) = app.world.get::<AiPerception3D>(entity) {
        build_perception(tree, state, parent, perc, app.world.get::<AiPerceptionRuntime3D>(entity));
    }
    if let Some(stim) = app.world.get::<AiStimulusSource3D>(entity) {
        build_stimulus(tree, state, parent, stim);
    }
    if let Some(veh) = app.world.get::<Vehicle3D>(entity) {
        build_vehicle(tree, state, parent, veh, app.world.get::<VehicleRuntime3D>(entity));
    }
    if let Some(cloth) = app.world.get::<Cloth3D>(entity) {
        build_cloth(tree, state, parent, cloth);
    }
    if let Some(soft) = app.world.get::<SoftBody3D>(entity) {
        build_soft_body(tree, state, parent, soft);
    }
}

fn build_bt_agent(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    bt: &BehaviorTreeAgent3D,
    runtime: Option<&BehaviorTreeRuntime3D>,
) {
    let open = !state.canvas_fields_folded.contains("Fold_BehaviorTreeAgent3D");
    component_header(tree, state, parent, "Fold_BehaviorTreeAgent3D", Some((ic::GIT_BRANCH, pk::INFO)), "Behavior Tree Agent 3D", open, Some(("CompMenu_BehaviorTreeAgent3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspW12BtBody");
    tree.add_child(parent, sec);

    checkbox_row(tree, sec, "W12BtEnabledToggle", "Enabled", bt.enabled);
    slider_row(tree, state, sec, "W12BtTickInterval", "Tick Interval", bt.tick_interval_secs, 0.0, 0.5);

    let has_asset = !bt.asset_path.trim().is_empty();
    let asset_lbl = if has_asset {
        format!("Asset: {}", bt.asset_path)
    } else {
        "Asset: (inline preset)".to_string()
    };
    let asset_row = kit::row(tree, "W12BtAssetRow", crate::insp_widgets::FIELD_H, 4.0, [0.0; 2]);
    let info = kit::text_grow(tree, "W12BtAssetInfo", &asset_lbl, 10.5, pk::MUTED, FontKind::Mono);
    let ping = crate::insp_widgets::ping_icon_btn(tree, state, "Btn_W12BtPingAsset", has_asset,
        if has_asset { "Locate Behavior Tree Asset in Project" } else { "Inline preset (no project asset)" });
    tree.add_child(asset_row, info);
    tree.add_child(asset_row, ping);
    tree.add_child(sec, asset_row);

    let presets = kit::row(tree, "W12BtPresetsRow", 24.0, 4.0, [0.0; 2]);
    for (id, label, color) in [
        ("W12BtPresetPatrol", "Patrol & Chase", pk::TEXT),
        ("W12BtPresetGuard", "Guard Alert", pk::TEXT),
        ("W12BtClearTree", "Clear", pk::MUTED),
    ] {
        let btn = compact_btn(tree, state, id, label, false, color);
        tree.add_child(presets, btn);
    }
    tree.add_child(sec, presets);

    let active_tree = bt.inline_tree.as_ref().or_else(|| runtime.and_then(|rt| rt.loaded_asset.as_deref()));
    if let Some(asset) = active_tree {
        let hdr = kit::text(
            tree,
            "W12BtTreeName",
            &format!("{} ({} nodes)", asset.name, asset.nodes.len()),
            10.5,
            pk::HI,
            FontKind::SansSemibold,
            None,
        );
        tree.add_child(sec, hdr);
        for (idx, node) in asset.nodes.iter().take(12).enumerate() {
            let (badge, color) = status_badge(runtime.and_then(|rt| rt.runner.node_status(idx)));
            let line = kit::text(
                tree,
                &format!("W12BtNode_{idx}"),
                &format!("[{badge}] #{} {}", node.id, node.name),
                10.0,
                color,
                FontKind::Mono,
                None,
            );
            tree.add_child(sec, line);
        }
        if asset.nodes.len() > 12 {
            let more = kit::text(tree, "W12BtNodesMore", &format!("... +{} more node(s)", asset.nodes.len() - 12), 10.0, pk::MUTED, FontKind::Mono, None);
            tree.add_child(sec, more);
        }
    }

    if let Some(rt) = runtime {
        let bb_hdr = kit::text(tree, "W12BtBbHdr", "Live Blackboard", 10.5, pk::HI, FontKind::SansSemibold, None);
        tree.add_child(sec, bb_hdr);
        let entries = rt.blackboard.snapshot_entries();
        if entries.is_empty() {
            let empty = kit::text(tree, "W12BtBbEmpty", "(empty)", 10.0, pk::MUTED, FontKind::Mono, None);
            tree.add_child(sec, empty);
        } else {
            for (idx, entry) in entries.iter().take(8).enumerate() {
                let txt = format!("{} = {}", entry.key, format_bb_value(&entry.value));
                let row = kit::text(tree, &format!("W12BtBb_{idx}"), &txt, 10.0, pk::TEXT, FontKind::Mono, None);
                tree.add_child(sec, row);
            }
        }
    }

    let rem = kit::text_btn(tree, state, "Remove_BehaviorTreeAgent3D", None, "Remove Behavior Tree Agent", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn build_perception(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    perc: &AiPerception3D,
    runtime: Option<&AiPerceptionRuntime3D>,
) {
    let open = !state.canvas_fields_folded.contains("Fold_AiPerception3D");
    component_header(tree, state, parent, "Fold_AiPerception3D", Some((ic::EYE, pk::INFO)), "AI Perception 3D", open, Some(("CompMenu_AiPerception3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspW12PercBody");
    tree.add_child(parent, sec);

    let cfg = &perc.config;
    checkbox_row(tree, sec, "W12PercEnabledToggle", "Enabled", perc.enabled);
    checkbox_row(tree, sec, "W12PercRequireLosToggle", "Require LOS", cfg.require_line_of_sight);
    slider_row(tree, state, sec, "W12PercVisionRange", "Vision Range", cfg.vision_range, 1.0, 60.0);
    slider_row(tree, state, sec, "W12PercVisionHalfAngle", "Vision Half Angle", cfg.vision_half_angle_deg, 5.0, 180.0);
    slider_row(tree, state, sec, "W12PercPeripheralRange", "Peripheral Range", cfg.peripheral_range, 0.0, 15.0);
    slider_row(tree, state, sec, "W12PercHearingRange", "Hearing Range", cfg.hearing_range, 0.0, 60.0);
    slider_row(tree, state, sec, "W12PercMemoryDuration", "Memory Duration", cfg.memory_duration_secs, 0.5, 30.0);

    if let Some(rt) = runtime {
        let (summary, color) = if let Some(target) = &rt.state.primary_target {
            (
                format!(
                    "Target #{} · awareness {:.0}% · vis:{} heard:{}",
                    target.target_id,
                    target.awareness * 100.0,
                    target.currently_visible,
                    target.currently_heard
                ),
                pk::WARN,
            )
        } else {
            (format!("No target ({} record(s))", rt.state.records.len()), pk::MUTED)
        };
        let status = kit::text(tree, "W12PercRuntimeReadout", &summary, 10.5, color, FontKind::Mono, None);
        tree.add_child(sec, status);
    }

    let rem = kit::text_btn(tree, state, "Remove_AiPerception3D", None, "Remove AI Perception 3D", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn build_stimulus(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, stim: &AiStimulusSource3D) {
    let open = !state.canvas_fields_folded.contains("Fold_AiStimulusSource3D");
    component_header(tree, state, parent, "Fold_AiStimulusSource3D", Some((ic::ACTIVITY, pk::OK)), "AI Stimulus Source 3D", open, Some(("CompMenu_AiStimulusSource3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspW12StimBody");
    tree.add_child(parent, sec);

    checkbox_row(tree, sec, "W12StimEnabledToggle", "Enabled", stim.enabled);
    checkbox_row(tree, sec, "W12StimVisibleToggle", "Visible", stim.visible);
    slider_row(tree, state, sec, "W12StimVisMult", "Visibility Mult", stim.visibility_multiplier, 0.0, 3.0);
    slider_row(tree, state, sec, "W12StimNoiseRadius", "Noise Radius", stim.noise_radius, 0.0, 40.0);
    slider_row(tree, state, sec, "W12StimNoiseLoudness", "Noise Loudness", stim.noise_loudness, 0.0, 2.0);

    let team_row = kit::row(tree, "W12StimTeamRow", 24.0, 4.0, [0.0; 2]);
    let lbl = kit::text(tree, "W12StimTeamLbl", "Team", 11.0, pk::MUTED, FontKind::Sans, Some(40.0));
    tree.add_child(team_row, lbl);
    for (team, id, text) in [
        (0u32, "W12StimTeam_0", "Team 0"),
        (1u32, "W12StimTeam_1", "Team 1"),
        (2u32, "W12StimTeam_2", "Team 2"),
    ] {
        let active = stim.team_id == team;
        let btn = compact_btn(tree, state, id, text, active, if active { pk::PINK } else { pk::TEXT });
        tree.add_child(team_row, btn);
    }
    tree.add_child(sec, team_row);

    let rem = kit::text_btn(tree, state, "Remove_AiStimulusSource3D", None, "Remove AI Stimulus Source", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn build_vehicle(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    veh: &Vehicle3D,
    runtime: Option<&VehicleRuntime3D>,
) {
    let open = !state.canvas_fields_folded.contains("Fold_Vehicle3D");
    component_header(tree, state, parent, "Fold_Vehicle3D", Some((ic::BOX, pk::WARN)), "Vehicle 3D", open, Some(("CompMenu_Vehicle3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspW12VehBody");
    tree.add_child(parent, sec);

    checkbox_row(tree, sec, "W12VehEnabledToggle", "Enabled", veh.enabled);
    slider_row(tree, state, sec, "W12VehEngineForce", "Engine Force", veh.engine_force_max, 1000.0, 30000.0);
    slider_row(tree, state, sec, "W12VehBrakeForce", "Brake Force", veh.brake_force_max, 1000.0, 40000.0);
    slider_row(tree, state, sec, "W12VehMaxSteer", "Max Steer (deg)", veh.max_steer_angle_deg, 5.0, 60.0);
    slider_row(tree, state, sec, "W12VehAckermann", "Ackermann", veh.ackermann_factor, 0.0, 1.0);
    slider_row(tree, state, sec, "W12VehAntiRoll", "Anti-Roll", veh.anti_roll_stiffness, 0.0, 15000.0);
    slider_row(tree, state, sec, "W12VehMaxSpeed", "Max Speed (m/s)", veh.max_speed_mps, 5.0, 100.0);

    let drive_hdr = kit::text(tree, "W12VehDriveHdr", "Live Drive Controls", 11.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(sec, drive_hdr);
    slider_row(tree, state, sec, "W12VehThrottle", "Throttle", veh.throttle, -1.0, 1.0);
    slider_row(tree, state, sec, "W12VehSteer", "Steer", veh.steer, -1.0, 1.0);
    slider_row(tree, state, sec, "W12VehBrake", "Brake", veh.brake, 0.0, 1.0);
    checkbox_row(tree, sec, "W12VehHandbrake", "Handbrake", veh.handbrake);

    if let Some(rt) = runtime {
        let tel = format!(
            "Speed: {:.1} m/s · Grounded: {}/{}",
            rt.speed_mps,
            rt.grounded_wheels,
            veh.wheels.len()
        );
        let readout = kit::text(tree, "W12VehTelemetry", &tel, 10.5, pk::OK, FontKind::Mono, None);
        tree.add_child(sec, readout);
    }

    let rem = kit::text_btn(tree, state, "Remove_Vehicle3D", None, "Remove Vehicle 3D", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn pin_mode_label(mode: ClothPinMode) -> &'static str {
    match mode {
        ClothPinMode::TopEdge => "Pin: TopEdge",
        ClothPinMode::TopCorners => "Pin: TopCorners",
        ClothPinMode::LeftEdge => "Pin: LeftEdge",
        ClothPinMode::FourCorners => "Pin: FourCorners",
        ClothPinMode::None => "Pin: None",
        ClothPinMode::Custom => "Pin: Custom",
    }
}

fn build_cloth(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, cloth: &Cloth3D) {
    let open = !state.canvas_fields_folded.contains("Fold_Cloth3D");
    component_header(tree, state, parent, "Fold_Cloth3D", Some((ic::SHAPES, pk::INFO)), "Cloth 3D", open, Some(("CompMenu_Cloth3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspW12ClothBody");
    tree.add_child(parent, sec);

    checkbox_row(tree, sec, "W12ClothEnabledToggle", "Enabled", cloth.enabled);
    slider_row(tree, state, sec, "W12ClothWidth", "Width", cloth.width, 0.5, 10.0);
    slider_row(tree, state, sec, "W12ClothHeight", "Height", cloth.height, 0.5, 10.0);

    let pin_btn = kit::text_btn(tree, state, "W12ClothPinCycle", None, pin_mode_label(cloth.pin_mode), false, 22.0, true, false, pk::TEXT);
    tree.add_child(sec, pin_btn);

    slider_row(tree, state, sec, "W12ClothStretchComp", "Stretch Comp.", cloth.stretch_compliance, 0.0, 0.05);
    slider_row(tree, state, sec, "W12ClothBendComp", "Bend Comp.", cloth.bend_compliance, 0.0, 0.5);
    slider_row(tree, state, sec, "W12ClothDamping", "Damping", cloth.damping, 0.0, 0.2);
    slider_row(tree, state, sec, "W12ClothWindX", "Wind X", cloth.wind_velocity[0], -10.0, 10.0);
    slider_row(tree, state, sec, "W12ClothWindZ", "Wind Z", cloth.wind_velocity[2], -10.0, 10.0);
    slider_row(tree, state, sec, "W12ClothWindTurb", "Turbulence", cloth.wind_turbulence, 0.0, 2.0);
    checkbox_row(tree, sec, "W12ClothCollideToggle", "Collide Scene", cloth.collide_with_scene);
    checkbox_row(tree, sec, "W12ClothDoubleSidedToggle", "Double Sided", cloth.double_sided);
    checkbox_row(tree, sec, "W12ClothCastShadowsToggle", "Cast Shadows", cloth.cast_shadows);

    let rem = kit::text_btn(tree, state, "Remove_Cloth3D", None, "Remove Cloth 3D", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}

fn build_soft_body(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, soft: &SoftBody3D) {
    let open = !state.canvas_fields_folded.contains("Fold_SoftBody3D");
    component_header(tree, state, parent, "Fold_SoftBody3D", Some((ic::CIRCLE, pk::INFO)), "Soft Body 3D", open, Some(("CompMenu_SoftBody3D", ic::MORE_VERTICAL)));
    if !open { return; }
    let sec = section_body(tree, "InspW12SoftBody");
    tree.add_child(parent, sec);

    checkbox_row(tree, sec, "W12SoftEnabledToggle", "Enabled", soft.enabled);
    let shape_lbl = match soft.shape {
        SoftBodyShape::Box { .. } => "Shape: Box (click to toggle)",
        SoftBodyShape::Sphere { .. } => "Shape: Sphere (click to toggle)",
    };
    let shape_btn = kit::text_btn(tree, state, "W12SoftShapeToggle", None, shape_lbl, false, 22.0, true, false, pk::TEXT);
    tree.add_child(sec, shape_btn);

    slider_row(tree, state, sec, "W12SoftMass", "Total Mass", soft.total_mass, 0.5, 50.0);
    slider_row(tree, state, sec, "W12SoftStretchComp", "Stretch Comp.", soft.stretch_compliance, 0.0, 0.05);
    slider_row(tree, state, sec, "W12SoftVolumeComp", "Volume Comp.", soft.volume_compliance, 0.0, 0.02);
    slider_row(tree, state, sec, "W12SoftDamping", "Damping", soft.damping, 0.0, 0.2);
    slider_row(tree, state, sec, "W12SoftFriction", "Friction", soft.friction, 0.0, 1.0);
    checkbox_row(tree, sec, "W12SoftCollideToggle", "Collide Scene", soft.collide_with_scene);
    checkbox_row(tree, sec, "W12SoftCastShadowsToggle", "Cast Shadows", soft.cast_shadows);

    let rem = kit::text_btn(tree, state, "Remove_SoftBody3D", None, "Remove Soft Body 3D", false, 22.0, true, false, pk::MUTED);
    tree.add_child(sec, rem);
}
