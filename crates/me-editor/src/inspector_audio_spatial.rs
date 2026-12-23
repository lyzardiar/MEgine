//! Space and listener readouts for the Audio Inspector.

use super::{EditorState, FontKind, Source, actions, ic, kit, pk, ui};
use actions::listener::{host_name, inactive_ancestor, order, recovery_targets, standby_count};
use me_app::App;
use me_audio::{AudioListener, AudioSource};
use me_base::Vec3;
use me_ecs::{Entity, WorldTransform};
use me_render::{Camera3D, CameraProjection};
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};

pub(super) fn build_source(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, source: &Source, width: f32) {
    let listener = me_scene::resolve_scene_audio_listener(&app.world);
    let position = app.world.get::<WorldTransform>(entity).map_or(Vec3::ZERO, WorldTransform::translation);
    let position = if position.is_finite() { position } else { listener.position };
    let values = AudioSource { spatial: source.spatial, volume: source.volume, min_distance: source.min, max_distance: source.max, ..Default::default() };
    let (gain, pan) = values.effective_gain_pan(&listener, position);
    if !source.spatial {
        ui::wrapped_text(tree, parent, "AudioSpatialReadout", &format!("2D Non-Spatial · Bypass distance & listener · Gain {gain:.2} · Pan 0.00 (C)"), width, pk::MUTED);
        return;
    }

    super::number_pair(tree, state, parent, [("AudioEdit_MinDist", "Min Distance (u)", format!("{:.2}", source.min)), ("AudioEdit_MaxDist", "Max Distance (u)", format!("{:.2}", source.max))], width, false);
    if state.audio.number.as_ref().is_some_and(|draft| actions::distance_field(&draft.id) && draft.rejected && draft.belongs_to(state)) {
        ui::wrapped_text(tree, parent, "AudioDistanceInputError", "Enter a finite distance >= 0.01", width, pk::ERR);
    }
    let range = actions::effective_range(source);
    if !actions::valid_distance(source) {
        let card = warning(tree, parent, "AudioInvalidRangeBanner", &format!("Authored range [{:.2}, {:.2}] is invalid; runtime sanitizes to [{:.2}, {:.2}]", source.min, source.max, range.0, range.1), width);
        button(tree, state, card, "AudioFixRangeBtn", "Normalize Range", width - 14.0, !state.is_playing && actions::editable_source(state) == Some(entity));
    } else if state.audio.distance_adjusted == Some((entity, source.min, source.max)) {
        ui::wrapped_text(tree, parent, "AudioDistanceWarning", "Clamped to Min Distance + 0.01", width, pk::MUTED);
    }
    let distance = listener.position.distance(position);
    let (attenuation, _) = me_audio::evaluate_source_spatial(listener.position, listener.right, position, range.0, range.1);
    curve(tree, parent, width, range, distance, attenuation);

    let readout = ui::column(tree, "AudioSpatialReadout", width, 0.0);
    tree.add_child(parent, readout);
    if let Some(winner) = listener.active {
        let title = format!("Listener: '{}' (#{} · Tier {})", host_name(app, winner), listener.active_record_id.unwrap_or(winner.to_bits()), listener.tier.unwrap_or(0));
        ui::wrapped_text(tree, readout, "AudioSpatialReadout::Listener", &title, width, pk::TEXT);
    }
    let pan_side = if pan > 0.005 { "R" } else if pan < -0.005 { "L" } else { "C" };
    let text = if distance >= range.1 { format!("Dist {distance:.2} u >= Max · Gain 0.00 (-80 dB · Muted, Voice Kept Playing) · Pan {pan:+.2} ({pan_side})") }
        else { format!("Dist {distance:.2} u · Gain {gain:.2} ({:+.1} dB) · Pan {pan:+.2} ({pan_side})", me_audio::linear_to_decibels(gain)) };
    ui::wrapped_text(tree, readout, "AudioSpatialReadout::Value", &text, width, pk::MUTED);
    let dz = (listener.position.z - position.z).abs();
    if state.scene_is_2d && dz >= 1.0 && listener.active.and_then(|entity| app.world.get::<Camera3D>(entity)).is_some_and(|camera| camera.projection == CameraProjection::Orthographic) {
        ui::wrapped_text(tree, readout, "Audio2DZOffsetHint", &format!("Active listener has ΔZ = {dz:.1} u; attach listener at Z = 0 for full ±1.0 pan"), width, pk::INFO);
    }
    if listener.active.is_none() { recovery(tree, app, state, parent, width); }
}

fn curve(tree: &mut UiTree, parent: UiNodeId, width: f32, (min, max): (f32, f32), distance: f32, attenuation: f32) {
    ui::text(tree, parent, "AudioAttenCurveLabel", "Attenuation Curve", pk::TEXT, false);
    let id = "AudioAttenCurveBox";
    let graph = tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(width), height: Some(36.0), corner_radius: 0.0, fill_color: pk::ZEBRA, border_width: 1.0, border_color: pk::INPUT_BORDER, clip_children: true, ..Default::default() });
    tree.add_child(parent, graph);
    let x = |d: f32| 4.0 + (width - 8.0) * (d / (1.25 * max)).clamp(0.0, 1.0);
    let (near, far) = (x(min), x(max));
    ui::thin(tree, graph, format!("{id}::Full"), 4.0, 4.0, (near - 4.0).max(0.5), 1.0, pk::IC_AUDIO);
    for step in 0..26 {
        let dx = (far - near) / 26.0;
        ui::thin(tree, graph, format!("{id}::Falloff{step}"), near + step as f32 * dx, 4.0 + step as f32, dx.max(1.0), 1.0, pk::IC_AUDIO);
    }
    ui::thin(tree, graph, format!("{id}::Zero"), far, 30.0, width - 4.0 - far, 1.0, pk::IC_AUDIO);
    ui::thin(tree, graph, format!("{id}::Distance"), x(distance) - 1.0, 3.0, 2.0, 29.0, pk::INFO);
    ui::wrapped_text(tree, parent, "AudioAttenCurveBox::Scale", &format!("0 · Min {min:.2} · Max {max:.2} u"), width, pk::MUTED);
    ui::wrapped_text(tree, parent, "AudioAttenCurveBox::Sample", &format!("d = {distance:.2} u · G = {attenuation:.2}"), width, pk::INFO);
}

fn recovery(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let card = warning(tree, parent, "AudioNoListenerBanner", "No Active AudioListener · Using Fallback Origin (0, 0, 0), Right +X", width);
    let w = width - 14.0;
    ui::wrapped_text(tree, card, "AudioNoListenerBanner::Voice", "Active voices keep playing around world origin.", w, pk::TEXT);
    let (camera, disabled) = recovery_targets(app);
    let editable = !state.is_playing && !state.is_paused;
    if let Some(camera) = camera { button(tree, state, card, "AudioFixAttachToCamBtn", &format!("Attach Listener to '{}'", host_name(app, camera)), w, editable && !state.locked_entities.contains(&camera.to_bits())); }
    if let Some(listener) = disabled { button(tree, state, card, "AudioFixEnableExistingLstBtn", &format!("Enable '{}'", host_name(app, listener)), w, editable && !state.locked_entities.contains(&listener.to_bits())); }
    button(tree, state, card, "CreateAudioListenerBtn", "Create Audio Listener", w, editable);
}

pub(super) fn build_listener(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(component) = app.world.get::<AudioListener>(entity) else { return; };
    let body = ui::column(tree, "InspAudioListenerBody", width, 8.0);
    tree.add_child(parent, body);
    let w = width - 16.0;
    let editable = !state.is_playing && !state.is_paused;
    let unlocked = |e: Entity| !state.locked_entities.contains(&e.to_bits());
    ui::toggle(tree, state, body, "AudioLstEnabledToggle", "Enabled", w, component.enabled, editable && unlocked(entity));
    let listener = me_scene::resolve_scene_audio_listener(&app.world);
    let inactive = inactive_ancestor(app, entity);
    let camera = app.world.get::<Camera3D>(entity);
    let tier = listener.tier.unwrap_or(0);
    let card = |tree: &mut UiTree, label: &str, color| status(tree, body, label, w, color);
    let btn = |tree: &mut UiTree, parent, id, label, navigation| {
        let allowed = if matches!(id, "AudioLstDisableOthersBtn" | "AudioLstMakeOnlyActiveBtn") {
            listener.active.into_iter().chain(listener.conflicts.iter().copied()).filter(|other| *other != entity).all(unlocked)
        } else { unlocked(entity) };
        button(tree, state, parent, id, label, w - 14.0, navigation || editable && allowed);
    };
    if listener.active == Some(entity) {
        let conflict = !listener.conflicts.is_empty();
        let status = if conflict { card(tree, &format!("Active Winner (1 of {} in Tier {tier} · Duplicates muted)", listener.conflict_record_ids.len()), pk::WARN) }
            else if tier == 1 { card(tree, "Active Spatial Listener (Tier 1 · Standby Camera Fallback)", pk::INFO) }
            else { card(tree, "Active Spatial Listener (Tier 0 · Primary)", pk::OK) };
        let (p, r) = (listener.position, listener.right);
        coordinates(tree, status, "AudioListenerPosition", "Pos", p, w - 14.0);
        coordinates(tree, status, "AudioListenerRight", "Right", r, w - 14.0);
        if app.world.get::<WorldTransform>(entity).is_some_and(|transform| {
            let length_squared = Vec3::from_slice(&transform.matrix[..3]).length_squared();
            !length_squared.is_finite() || length_squared <= 1e-4
        }) { ui::text(tree, status, "AudioListenerRightFallback", "Right fallback +X", pk::MUTED, false); }
        if conflict {
            for &other in &listener.conflicts {
                let (order, id, _) = order(app, other);
                ui::wrapped_text(tree, status, &format!("AudioListenerDuplicate_{}", other.to_bits()), &format!("'{}' (#{id}, order {order})", host_name(app, other)), w - 14.0, pk::TEXT);
            }
            btn(tree, status, "AudioLstSelectConflictBtn", "Select Next Duplicate", true);
            btn(tree, status, "AudioLstDisableOthersBtn", "Disable Other Listeners", false);
        } else if tier == 1 {
            ui::wrapped_text(tree, status, "AudioListenerHost", "No Tier 0 listener. This camera provides fallback audio.", w - 14.0, pk::TEXT);
            btn(tree, status, "AudioLstActivateCamBtn", "Activate This Camera", false);
        } else {
            let host = if camera.is_some() { "Active Camera3D" } else { "Independent listener" };
            let count = standby_count(app);
            ui::wrapped_text(tree, status, "AudioListenerHost", &format!("{host} · {count} standby camera listener(s) ready"), w - 14.0, pk::TEXT);
        }
    } else if let Some(winner) = listener.active && listener.conflicts.contains(&entity) {
        let (winner_order, winner_id, _) = order(app, winner);
        let (own_order, _, _) = order(app, entity);
        let status = card(tree, &format!("Shadowed Duplicate Listener (Tier {tier} Conflict · {} Active)", listener.conflict_record_ids.len()), pk::WARN);
        ui::wrapped_text(tree, status, "AudioListenerWinner", &format!("'{}' (#{winner_id}, order {winner_order}) wins over this entity (order {own_order}).", host_name(app, winner)), w - 14.0, pk::TEXT);
        btn(tree, status, "AudioLstSelectWinnerBtn", "Select Active Listener", true);
        btn(tree, status, "AudioLstMakeOnlyActiveBtn", "Make Primary (Disable Others)", false);
        btn(tree, status, "AudioLstDisableSelfBtn", "Disable This Listener", false);
        btn(tree, status, "AudioLstRemoveSelfBtn", "Remove Component", false);
    } else if let Some(winner) = listener.active && tier == 0 && component.enabled && inactive.is_none()
        && camera.is_some_and(|camera| !camera.active) && app.world.get::<WorldTransform>(entity).is_some() {
        let status = card(tree, "Standby on Inactive Camera (Tier 1 · No Conflict)", pk::MUTED);
        let (_, id, _) = order(app, winner);
        ui::wrapped_text(tree, status, "AudioListenerStandby", &format!("'{}' (#{id}) is active. This listener takes over when its camera becomes active and wins arbitration.", host_name(app, winner)), w - 14.0, pk::TEXT);
        btn(tree, status, "AudioLstSelectWinnerBtn", "Select Active Listener", true);
    } else {
        let label = if !component.enabled { "Listener Disabled" } else if inactive.is_some() { "Inactive in Hierarchy" } else { "Waiting for World Transform" };
        let status = card(tree, label, pk::MUTED);
        if inactive.is_some() { btn(tree, status, "AudioLstSelectInactiveAncestorBtn", "Select Inactive Ancestor", true); }
        if listener.active.is_none() { warning(tree, body, "AudioListenerFallback", "Scene falls back to Origin (0, 0, 0), Right +X", w); }
    }
}

fn coordinates(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, v: Vec3, width: f32) {
    let value = format!("{label} ({:+.2}, {:+.2}, {:+.2})", v.x, v.y, v.z);
    if kit::measure(&value, 11.0, FontKind::Mono) <= width { ui::text(tree, parent, id, &value, pk::TEXT, true); }
    else { ui::wrapped_text(tree, parent, id, &value, width, pk::TEXT); }
}

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, width: f32, enabled: bool) {
    let node = ui::button(tree, state, parent, id, None, label, width, pk::TEXT, enabled, false);
    ui::wrap_button_label(tree, node, label, width, if enabled { pk::TEXT } else { pk::DIM });
}

fn status(tree: &mut UiTree, parent: UiNodeId, label: &str, width: f32, color: [f32; 4]) -> UiNodeId {
    if color == pk::WARN { return warning(tree, parent, "AudioListenerStatus", label, width); }
    let card = ui::column(tree, "AudioListenerStatus", width, 6.0);
    tree.get_mut(card).unwrap().style.fill_color = pk::ZEBRA;
    tree.add_child(parent, card);
    ui::wrapped_text_with_font(tree, card, "AudioListenerStatus::Badge", label, width - 14.0, color, FontKind::SansSemibold);
    card
}

fn warning(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, width: f32) -> UiNodeId {
    let card = ui::column(tree, id, width, 6.0);
    let style = &mut tree.get_mut(card).unwrap().style;
    style.border_width = 1.0;
    style.border_color = pk::WARN;
    style.fill_color = [0.24, 0.18, 0.08, 1.0];
    tree.add_child(parent, card);
    let icon = kit::icon(tree, format!("{id}::Icon"), ic::TRIANGLE_ALERT, 13.0, pk::WARN);
    tree.add_child(card, icon);
    ui::wrapped_text_with_font(tree, card, &format!("{id}::Badge"), label, width - 14.0, pk::WARN, FontKind::SansSemibold);
    card
}
