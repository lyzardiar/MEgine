//! Inspector section for `ReflectionProbe3D` components.

use crate::insp_widgets::{checkbox_row, component_header, prop_row, section_body, slider_row};
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::{
    ReflectionProbe3D, ReflectionProbeMode, ReflectionProbeRefreshMode,
    ReflectionProbeTimeSlicing,
};
use me_scene::{PendingReflectionProbeRenders, SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

pub(crate) const FOLD: &str = "Fold_ReflectionProbe3D";
pub(crate) const ADD_COMPONENT: &str = "AddComp_ReflectionProbe3D";

const RADIUS_MIN: f32 = 0.5;
const RADIUS_MAX: f32 = 100.0;
const BLEND_MAX: f32 = 20.0;
const NEAR_MIN: f32 = 0.01;
const NEAR_MAX: f32 = 10.0;
const FAR_MIN: f32 = 1.0;
const FAR_MAX: f32 = 1000.0;
const BOX_STEP: f32 = 1.0;

pub(crate) fn add_entry(state: &EditorState, app: &App, target: Option<Entity>) -> MenuEntry {
    let already_added = target.is_some_and(|e| app.world.get::<ReflectionProbe3D>(e).is_some());
    let enabled = target.is_some_and(|e| {
        crate::inspector_actions::components::blocked(state, app, e).is_empty()
            && app.world.get::<ReflectionProbe3D>(e).is_none()
    });
    let shortcut = if already_added { "Already added" } else { "" };
    item_ex(ADD_COMPONENT, Some(ic::GLOBE), "Reflection Probe", shortcut, enabled, false)
}

pub(crate) fn edit(
    state: &mut EditorState,
    app: &mut App,
    owner: Entity,
    probe: Option<ReflectionProbe3D>,
    label: &str,
) {
    let current = app.world.get::<ReflectionProbe3D>(owner).copied();
    if current == probe { return; }
    state.commit_tx(app, TransactionBatch {
        label: label.into(),
        ops: vec![SceneOp::SetReflectionProbe {
            entity_bits: owner.to_bits(),
            probe: probe.map(Box::new),
        }],
    });
}

fn add_component(state: &mut EditorState, app: &mut App) {
    let target = state.component_menu_target();
    state.close_menus();
    let Some(owner) = target.filter(|&e| crate::inspector_actions::components::blocked(state, app, e).is_empty()) else {
        return;
    };
    if app.world.get::<ReflectionProbe3D>(owner).is_none() {
        edit(state, app, owner, Some(ReflectionProbe3D::default()), "Add Reflection Probe");
    }
}

pub(crate) fn queue_render_now(app: &mut App, owner: Entity) {
    if !app.world.get::<ReflectionProbe3D>(owner).is_some_and(|p| p.mode == ReflectionProbeMode::Realtime) {
        return;
    }
    let mut pending = app.world.get_resource_or_insert_with(PendingReflectionProbeRenders::default);
    if !pending.0.contains(&owner) {
        pending.0.push(owner);
    }
}

#[allow(clippy::too_many_arguments)]
fn stepper_row(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    row_name: &str,
    label: &str,
    value_name: &str,
    value_text: &str,
    dec_id: &str,
    inc_id: &str,
) {
    let row = prop_row(tree, parent, row_name, label);
    let dec = kit::icon_btn(tree, state, dec_id, ic::MINUS, 22.0, 11.0, false, pk::TEXT);
    let val = kit::text_grow(tree, value_name, value_text, 11.5, pk::TEXT, FontKind::Sans);
    let inc = kit::icon_btn(tree, state, inc_id, ic::PLUS, 22.0, 11.0, false, pk::TEXT);
    tree.add_child(row, dec);
    tree.add_child(row, val);
    tree.add_child(row, inc);
}

fn seg_row(tree: &mut UiTree, state: &EditorState, body: UiNodeId, row_name: &str, label: &str, items: &[(&str, &str, bool)]) {
    let row = prop_row(tree, body, row_name, label);
    for &(id, text, active) in items {
        let btn = kit::text_btn(tree, state, id, None, text, false, 20.0, true, active, pk::TEXT);
        tree.add_child(row, btn);
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(probe) = app.world.get::<ReflectionProbe3D>(owner).copied() else { return; };
    let open = !state.canvas_fields_folded.contains(FOLD);
    component_header(tree, state, parent, FOLD, Some((ic::GLOBE, pk::IC_IMAGE)), "Reflection Probe", open, None);
    if !open { return; }
    let body = section_body(tree, "ReflectionProbe3DBody");
    let bits = owner.to_bits();

    checkbox_row(tree, body, &format!("ProbeEnabledToggle@{bits}"), "Enabled", probe.enabled);

    seg_row(tree, state, body, "ProbeModeRow", "Mode", &[
        (&format!("ProbeModeBaked@{bits}"), "Baked", probe.mode == ReflectionProbeMode::Baked),
        (&format!("ProbeModeRealtime@{bits}"), "Realtime", probe.mode == ReflectionProbeMode::Realtime),
    ]);

    seg_row(tree, state, body, "ProbeRefreshRow", "Refresh", &[
        (&format!("ProbeRefreshAwake@{bits}"), "Awake", probe.refresh_mode == ReflectionProbeRefreshMode::OnAwake),
        (&format!("ProbeRefreshFrame@{bits}"), "Frame", probe.refresh_mode == ReflectionProbeRefreshMode::EveryFrame),
        (&format!("ProbeRefreshScript@{bits}"), "Script", probe.refresh_mode == ReflectionProbeRefreshMode::ViaScripting),
    ]);

    seg_row(tree, state, body, "ProbeSliceRow", "Time Slicing", &[
        (&format!("ProbeSliceAll@{bits}"), "All", probe.time_slicing == ReflectionProbeTimeSlicing::AllFacesAtOnce),
        (&format!("ProbeSliceFace@{bits}"), "Face", probe.time_slicing == ReflectionProbeTimeSlicing::IndividualFaces),
        (&format!("ProbeSliceNone@{bits}"), "None", probe.time_slicing == ReflectionProbeTimeSlicing::NoTimeSlicing),
    ]);

    seg_row(tree, state, body, "ProbeResRow", "Resolution", &[
        (&format!("ProbeRes32@{bits}"), "32", probe.resolution == 32),
        (&format!("ProbeRes64@{bits}"), "64", probe.resolution == 64),
        (&format!("ProbeRes128@{bits}"), "128", probe.resolution == 128),
    ]);

    slider_row(tree, body, &format!("Slider_ProbeRadius@{bits}"), "Radius", probe.radius, RADIUS_MIN, RADIUS_MAX);
    checkbox_row(tree, body, &format!("ProbeBoxProjToggle@{bits}"), "Box Projection", probe.box_projection);

    for (axis, label) in [(0, "Box Size X"), (1, "Box Size Y"), (2, "Box Size Z")] {
        stepper_row(
            tree,
            state,
            body,
            &format!("ProbeBoxSizeRow{axis}"),
            label,
            &format!("ProbeBoxSizeValue{axis}"),
            &format!("{:.1} m", probe.box_size[axis]),
            &format!("ProbeBoxDec{axis}@{bits}"),
            &format!("ProbeBoxInc{axis}@{bits}"),
        );
    }

    slider_row(tree, body, &format!("Slider_ProbeBlendDist@{bits}"), "Blend Distance", probe.blend_distance, 0.0, BLEND_MAX);
    stepper_row(
        tree, state, body, "ProbeImportanceRow", "Importance", "ProbeImportanceValue",
        &probe.importance.to_string(),
        &format!("ProbeImportanceDec@{bits}"),
        &format!("ProbeImportanceInc@{bits}"),
    );
    slider_row(tree, body, &format!("Slider_ProbeNear@{bits}"), "Near Clip", probe.near_clip, NEAR_MIN, NEAR_MAX);
    slider_row(tree, body, &format!("Slider_ProbeFar@{bits}"), "Far Clip", probe.far_clip, FAR_MIN, FAR_MAX);
    seg_row(tree, state, body, "ProbeSlotRow", "Slot", &[
        (&format!("ProbeSlot0@{bits}"), "0", probe.slot == 0),
        (&format!("ProbeSlot1@{bits}"), "1", probe.slot == 1),
        (&format!("ProbeSlot2@{bits}"), "2", probe.slot == 2),
        (&format!("ProbeSlot3@{bits}"), "3", probe.slot == 3),
    ]);

    if probe.mode == ReflectionProbeMode::Realtime {
        let render_now = kit::text_btn(
            tree, state, &format!("ProbeRenderNowBtn@{bits}"), Some(ic::REFRESH_CW),
            "Render Now", false, 22.0, true, false, pk::HI,
        );
        tree.add_child(body, render_now);
    }
    let rm = kit::text_btn(
        tree, state, &format!("RemoveProbeBtn@{bits}"), Some(ic::TRASH_2),
        "Remove Probe", false, 22.0, true, false, pk::ERR,
    );
    tree.add_child(body, rm);
    tree.add_child(parent, body);
}

fn parse_entity(id: &str, prefix: &str) -> Option<Entity> {
    let bits = id.strip_prefix(prefix)?.parse::<u64>().ok()?;
    Entity::try_from_bits(bits)
}

fn edit_probe(
    name: &str,
    prefix: &str,
    label: &str,
    state: &mut EditorState,
    app: &mut App,
    mutate: impl FnOnce(&mut ReflectionProbe3D),
) -> bool {
    let Some(owner) = parse_entity(name, prefix) else { return false; };
    if let Some(mut probe) = app.world.get::<ReflectionProbe3D>(owner).copied() {
        mutate(&mut probe);
        edit(state, app, owner, Some(probe.normalized()), label);
    }
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == ADD_COMPONENT {
        add_component(state, app);
        return true;
    }
    if let Some(owner) = parse_entity(name, "ProbeRenderNowBtn@") {
        queue_render_now(app, owner);
        return true;
    }
    if let Some(owner) = parse_entity(name, "RemoveProbeBtn@") {
        edit(state, app, owner, None, "Remove Reflection Probe");
        return true;
    }
    for axis in 0..3 {
        if edit_probe(name, &format!("ProbeBoxDec{axis}@"), "Decrease Probe Box Size", state, app, |p| {
            p.box_size[axis] = (p.box_size[axis] - BOX_STEP).max(0.5);
        }) || edit_probe(name, &format!("ProbeBoxInc{axis}@"), "Increase Probe Box Size", state, app, |p| {
            p.box_size[axis] = (p.box_size[axis] + BOX_STEP).min(1000.0);
        }) {
            return true;
        }
    }
    for (slot, prefix) in [(0u8, "ProbeSlot0@"), (1, "ProbeSlot1@"), (2, "ProbeSlot2@"), (3, "ProbeSlot3@")] {
        if edit_probe(name, prefix, "Set Reflection Probe Slot", state, app, |p| p.slot = slot) {
            return true;
        }
    }
    edit_probe(name, "ProbeEnabledToggle@", "Toggle Reflection Probe", state, app, |p| p.enabled = !p.enabled)
        || edit_probe(name, "ProbeModeBaked@", "Set Reflection Probe Mode Baked", state, app, |p| p.mode = ReflectionProbeMode::Baked)
        || edit_probe(name, "ProbeModeRealtime@", "Set Reflection Probe Mode Realtime", state, app, |p| p.mode = ReflectionProbeMode::Realtime)
        || edit_probe(name, "ProbeRefreshAwake@", "Set Reflection Probe Refresh OnAwake", state, app, |p| p.refresh_mode = ReflectionProbeRefreshMode::OnAwake)
        || edit_probe(name, "ProbeRefreshFrame@", "Set Reflection Probe Refresh EveryFrame", state, app, |p| p.refresh_mode = ReflectionProbeRefreshMode::EveryFrame)
        || edit_probe(name, "ProbeRefreshScript@", "Set Reflection Probe Refresh ViaScripting", state, app, |p| p.refresh_mode = ReflectionProbeRefreshMode::ViaScripting)
        || edit_probe(name, "ProbeSliceAll@", "Set Probe Time Slicing All", state, app, |p| p.time_slicing = ReflectionProbeTimeSlicing::AllFacesAtOnce)
        || edit_probe(name, "ProbeSliceFace@", "Set Probe Time Slicing Individual", state, app, |p| p.time_slicing = ReflectionProbeTimeSlicing::IndividualFaces)
        || edit_probe(name, "ProbeSliceNone@", "Set Probe Time Slicing None", state, app, |p| p.time_slicing = ReflectionProbeTimeSlicing::NoTimeSlicing)
        || edit_probe(name, "ProbeRes32@", "Set Reflection Probe Resolution 32", state, app, |p| p.resolution = 32)
        || edit_probe(name, "ProbeRes64@", "Set Reflection Probe Resolution 64", state, app, |p| p.resolution = 64)
        || edit_probe(name, "ProbeRes128@", "Set Reflection Probe Resolution 128", state, app, |p| p.resolution = 128)
        || edit_probe(name, "ProbeBoxProjToggle@", "Toggle Probe Box Projection", state, app, |p| p.box_projection = !p.box_projection)
        || edit_probe(name, "ProbeImportanceDec@", "Decrease Probe Importance", state, app, |p| p.importance = p.importance.saturating_sub(1))
        || edit_probe(name, "ProbeImportanceInc@", "Increase Probe Importance", state, app, |p| p.importance = p.importance.saturating_add(1))
}

pub(crate) fn slider(state: &mut EditorState, app: &mut App, id: &str, t: f32) -> bool {
    if !t.is_finite() { return false; }
    let t = t.clamp(0.0, 1.0);
    edit_probe(id, "Slider_ProbeRadius@", "Edit Reflection Probe Radius", state, app, |p| {
        p.radius = RADIUS_MIN + t * (RADIUS_MAX - RADIUS_MIN);
    }) || edit_probe(id, "Slider_ProbeBlendDist@", "Edit Reflection Probe Blend Distance", state, app, |p| {
        p.blend_distance = t * BLEND_MAX;
    }) || edit_probe(id, "Slider_ProbeNear@", "Edit Reflection Probe Near Clip", state, app, |p| {
        p.near_clip = NEAR_MIN + t * (NEAR_MAX - NEAR_MIN);
        if p.far_clip <= p.near_clip { p.far_clip = p.near_clip + 1.0; }
    }) || edit_probe(id, "Slider_ProbeFar@", "Edit Reflection Probe Far Clip", state, app, |p| {
        p.far_clip = (FAR_MIN + t * (FAR_MAX - FAR_MIN)).max(p.near_clip + 0.1);
    })
}
