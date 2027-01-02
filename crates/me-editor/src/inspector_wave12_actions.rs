//! Actions, creation menus, Component menu entries, commands, sliders, and undo/redo
//! transactions for Wave 12 components:
//! `BehaviorTreeAgent3D`, `AiPerception3D`, `AiStimulusSource3D`, `Vehicle3D`, `Cloth3D`, `SoftBody3D`.

use crate::canvas_ops;
use crate::menu_engine::{MenuEntry, item_ex, submenu};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SiblingIndex, World};
use me_physics::{BodyKind, Cloth3D, ClothPinMode, Collider3D, ColliderShape3D, RigidBody3D, SoftBody3D, SoftBodyShape, Vehicle3D};
use me_render::MeshRenderer;
use me_scene::{
    AiPerception3D, AiStimulusSource3D, BehaviorTreeAgent3D, NavAgent3D, SceneLayer, SceneName,
    SceneOp, SceneTag, TransactionBatch,
};
use me_ui::icons::lucide as ic;

pub(crate) const CREATE_AI_AGENT: &str = "CreateAiAgentBtn";
pub(crate) const CREATE_VEHICLE: &str = "CreateVehicleBtn";
pub(crate) const CREATE_CLOTH: &str = "CreateClothBtn";
pub(crate) const CREATE_SOFT_BODY: &str = "CreateSoftBodyBtn";

pub(crate) const ADD_BT_AGENT: &str = "AddComp_BehaviorTreeAgent3D";
pub(crate) const ADD_PERCEPTION: &str = "AddComp_AiPerception3D";
pub(crate) const ADD_STIMULUS: &str = "AddComp_AiStimulusSource3D";
pub(crate) const ADD_VEHICLE: &str = "AddComp_Vehicle3D";
pub(crate) const ADD_CLOTH: &str = "AddComp_Cloth3D";
pub(crate) const ADD_SOFT_BODY: &str = "AddComp_SoftBody3D";

pub(crate) fn menu_kind(id: &str) -> Option<&'static str> {
    match id {
        CREATE_AI_AGENT => Some("ai_agent"),
        CREATE_VEHICLE => Some("vehicle"),
        CREATE_CLOTH => Some("cloth"),
        CREATE_SOFT_BODY => Some("soft_body"),
        _ => None,
    }
}

pub(crate) fn is_spawn_kind(kind: &str) -> bool {
    matches!(kind, "ai_agent" | "vehicle" | "cloth" | "soft_body")
}

pub(crate) fn creation_entries(playing: bool) -> Vec<MenuEntry> {
    let hint = if playing { "Read-only while playing" } else { "" };
    vec![
        item_ex(CREATE_AI_AGENT, Some(ic::GIT_BRANCH), "AI Agent", hint, !playing, false),
        item_ex(CREATE_VEHICLE, Some(ic::BOX), "Vehicle", hint, !playing, false),
        item_ex(CREATE_CLOTH, Some(ic::SHAPES), "Cloth", hint, !playing, false),
        item_ex(CREATE_SOFT_BODY, Some(ic::CIRCLE), "Soft Body", hint, !playing, false),
    ]
}

fn comp_entry(
    id: &str,
    icon: char,
    label: &str,
    can_add: bool,
    present: bool,
    locked: bool,
) -> MenuEntry {
    let hint = if present {
        "Already added"
    } else if locked {
        "GameObject is locked"
    } else {
        ""
    };
    item_ex(id, Some(icon), label, hint, can_add && !present, false)
}

pub(crate) fn ai_component_menu(app: &App, state: &EditorState, target: Option<Entity>, enabled: bool) -> MenuEntry {
    let locked = target.is_some_and(|e| state.locked_entities.contains(&e.to_bits()));
    let can_add = enabled && target.is_some() && !state.is_playing && !locked;
    submenu(
        "comp-ai",
        Some(ic::SPARKLES),
        "AI",
        vec![
            comp_entry(
                ADD_BT_AGENT,
                ic::GIT_BRANCH,
                "Behavior Tree Agent 3D",
                can_add,
                target.is_some_and(|e| app.world.get::<BehaviorTreeAgent3D>(e).is_some()),
                locked,
            ),
            comp_entry(
                ADD_PERCEPTION,
                ic::EYE,
                "AI Perception 3D",
                can_add,
                target.is_some_and(|e| app.world.get::<AiPerception3D>(e).is_some()),
                locked,
            ),
            comp_entry(
                ADD_STIMULUS,
                ic::ACTIVITY,
                "AI Stimulus Source 3D",
                can_add,
                target.is_some_and(|e| app.world.get::<AiStimulusSource3D>(e).is_some()),
                locked,
            ),
        ],
    )
}

pub(crate) fn physics_component_entries(app: &App, state: &EditorState, target: Option<Entity>) -> Vec<MenuEntry> {
    let locked = target.is_some_and(|e| state.locked_entities.contains(&e.to_bits()));
    let can_add = target.is_some() && !state.is_playing && !state.is_paused && !locked;
    let hint = |present: bool| {
        if target.is_none() {
            "Select an object"
        } else if state.is_playing || state.is_paused {
            "Read-only while playing"
        } else if locked {
            "GameObject is locked"
        } else if present {
            "Already added"
        } else {
            ""
        }
    };
    let make = |id, icon, label, present| {
        item_ex(id, Some(icon), label, hint(present), can_add && !present, false)
    };
    vec![
        make(ADD_VEHICLE, ic::BOX, "Vehicle 3D", target.is_some_and(|e| app.world.get::<Vehicle3D>(e).is_some())),
        make(ADD_CLOTH, ic::SHAPES, "Cloth 3D", target.is_some_and(|e| app.world.get::<Cloth3D>(e).is_some())),
        make(ADD_SOFT_BODY, ic::CIRCLE, "Soft Body 3D", target.is_some_and(|e| app.world.get::<SoftBody3D>(e).is_some())),
    ]
}

fn spawn_position(state: &mut EditorState, parent: Option<Entity>, default_y: f32) -> Vec3 {
    let context = state.open_menu == OpenMenu::SceneContext && parent.is_none();
    let pos = if parent.is_some() {
        Vec3::ZERO
    } else if context && let Some(point) = state.scene_context_position() {
        point + Vec3::Y * default_y
    } else if context && let Some(point) = state.scene_ctx_front {
        point
    } else {
        Vec3::Y * default_y
    };
    if context {
        state.clear_scene_context();
    }
    pos
}

fn plan_vehicle(app: &App, parent: Option<Entity>, position: Vec3) -> Option<SceneOp> {
    let siblings = canvas_ops::siblings(&app.world, parent);
    let name = crate::scene_ops::create::sibling_name(&app.world, &siblings, "Vehicle");
    let index = siblings.last().map_or(0, |&e| canvas_ops::order_key(&app.world, e).0.saturating_add(1));
    let layer = parent.and_then(|e| app.world.get::<SceneLayer>(e)).map_or(0, |v| v.0);
    let vehicle = Vehicle3D::default();
    let chassis_half = Vec3::new(0.9, 0.275, 2.1);
    let volume = (chassis_half.x * 2.0) * (chassis_half.y * 2.0) * (chassis_half.z * 2.0);
    let density = 1200.0 / volume;

    let mut authored = World::new();
    let root = authored
        .spawn((
            SceneName(name),
            LocalTransform::from_trs(position, Quat::IDENTITY, Vec3::ONE),
            SiblingIndex(index),
            SceneLayer(layer),
            SceneTag("Untagged".into()),
            RigidBody3D { kind: BodyKind::Dynamic, ..Default::default() },
            Collider3D { shape: ColliderShape3D::Cuboid { half_extents: chassis_half }, density, ..Default::default() },
            vehicle.clone(),
        ))
        .id();

    authored.spawn((
        SceneName("ChassisMesh".into()),
        ParentEntity(root),
        LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(1.8, 0.55, 4.2)),
        SiblingIndex(0),
        SceneLayer(layer),
        SceneTag("Untagged".into()),
        MeshRenderer { mesh_id: 0, base_color: [0.85, 0.24, 0.20, 1.0], metallic: 0.35, roughness: 0.32, ..Default::default() },
    ));

    for (wi, wheel) in vehicle.wheels.iter().enumerate() {
        authored.spawn((
            SceneName(wheel.name.clone()),
            ParentEntity(root),
            LocalTransform::from_trs(
                Vec3::from_array(wheel.connection_point),
                Quat::IDENTITY,
                Vec3::new(0.24, 0.72, 0.72),
            ),
            SiblingIndex((wi + 1) as u32),
            SceneLayer(layer),
            SceneTag("Untagged".into()),
            MeshRenderer { mesh_id: 0, base_color: [0.14, 0.14, 0.16, 1.0], metallic: 0.1, roughness: 0.75, ..Default::default() },
        ));
    }

    let subtree = me_scene::capture_scene_subtree(&mut authored, root)?;
    Some(SceneOp::PasteSubtree { subtree: Box::new(subtree), parent, root_offset: [0.0; 3] })
}

pub(crate) fn create_entity(kind: &str, state: &mut EditorState, app: &mut App, parent: Option<Entity>) {
    if state.is_playing || !state.can_create_under(app, parent) {
        return;
    }
    let (label, op, sync_preview) = match kind {
        "ai_agent" => {
            let pos = spawn_position(state, parent, 0.0);
            let local = LocalTransform::from_trs(pos, Quat::IDENTITY, Vec3::ONE);
            let Some(op) = crate::scene_ops::create::plan(app, parent, "AI Agent", local, |obj| {
                obj.insert((
                    MeshRenderer { mesh_id: 3, base_color: [0.22, 0.78, 0.88, 1.0], metallic: 0.15, roughness: 0.35, ..Default::default() },
                    NavAgent3D::default(),
                    BehaviorTreeAgent3D {
                        inline_tree: Some(me_ai::BehaviorTreeAsset::patrol_and_chase_preset()),
                        ..Default::default()
                    },
                    AiPerception3D::default(),
                ));
            }) else { return };
            ("Create AI Agent", op, false)
        }
        "vehicle" => {
            let pos = spawn_position(state, parent, 1.0);
            let Some(op) = plan_vehicle(app, parent, pos) else { return };
            ("Create Vehicle", op, false)
        }
        "cloth" => {
            let pos = spawn_position(state, parent, 3.0);
            let local = LocalTransform::from_trs(pos, Quat::IDENTITY, Vec3::ONE);
            let Some(op) = crate::scene_ops::create::plan(app, parent, "Cloth", local, |obj| {
                obj.insert(Cloth3D::default());
            }) else { return };
            ("Create Cloth", op, true)
        }
        "soft_body" => {
            let pos = spawn_position(state, parent, 3.0);
            let local = LocalTransform::from_trs(pos, Quat::IDENTITY, Vec3::ONE);
            let Some(op) = crate::scene_ops::create::plan(app, parent, "Soft Body", local, |obj| {
                obj.insert(SoftBody3D::default());
            }) else { return };
            ("Create Soft Body", op, true)
        }
        _ => return,
    };
    if state.commit_creation(app, TransactionBatch { label: label.into(), ops: vec![op] }) {
        if sync_preview {
            me_scene::sync_cloth_softbody_preview(&mut app.world);
        }
        state.focus_panel = FocusPanel::Hierarchy;
    }
}

fn can_edit(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && !state.locked_entities.contains(&entity.to_bits())
}

fn commit_op(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, op: SceneOp, sync_preview: bool) -> bool {
    if !can_edit(state, entity) {
        return false;
    }
    let ok = state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }).is_some();
    if ok && sync_preview {
        me_scene::sync_cloth_softbody_preview(&mut app.world);
    }
    ok
}

fn set_bt(state: &mut EditorState, app: &mut App, e: Entity, v: Option<BehaviorTreeAgent3D>, label: &str) -> bool {
    commit_op(state, app, e, label, SceneOp::SetBehaviorTreeAgent3D { entity_bits: e.to_bits(), value: v.map(Box::new) }, false)
}
fn set_perc(state: &mut EditorState, app: &mut App, e: Entity, v: Option<AiPerception3D>, label: &str) -> bool {
    commit_op(state, app, e, label, SceneOp::SetAiPerception3D { entity_bits: e.to_bits(), value: v.map(Box::new) }, false)
}
fn set_stim(state: &mut EditorState, app: &mut App, e: Entity, v: Option<AiStimulusSource3D>, label: &str) -> bool {
    commit_op(state, app, e, label, SceneOp::SetAiStimulusSource3D { entity_bits: e.to_bits(), value: v.map(Box::new) }, false)
}
fn set_veh(state: &mut EditorState, app: &mut App, e: Entity, v: Option<Vehicle3D>, label: &str) -> bool {
    commit_op(state, app, e, label, SceneOp::SetVehicle3D { entity_bits: e.to_bits(), value: v.map(Box::new) }, false)
}
fn set_cloth(state: &mut EditorState, app: &mut App, e: Entity, v: Option<Cloth3D>, label: &str) -> bool {
    commit_op(state, app, e, label, SceneOp::SetCloth3D { entity_bits: e.to_bits(), value: v.map(Box::new) }, true)
}
fn set_soft(state: &mut EditorState, app: &mut App, e: Entity, v: Option<SoftBody3D>, label: &str) -> bool {
    commit_op(state, app, e, label, SceneOp::SetSoftBody3D { entity_bits: e.to_bits(), value: v.map(Box::new) }, true)
}

fn edit_bt(state: &mut EditorState, app: &mut App, e: Entity, label: &str, f: impl FnOnce(&mut BehaviorTreeAgent3D)) {
    if let Some(mut v) = app.world.get::<BehaviorTreeAgent3D>(e).cloned() { f(&mut v); set_bt(state, app, e, Some(v), label); }
}
fn edit_perc(state: &mut EditorState, app: &mut App, e: Entity, label: &str, f: impl FnOnce(&mut AiPerception3D)) {
    if let Some(mut v) = app.world.get::<AiPerception3D>(e).cloned() { f(&mut v); set_perc(state, app, e, Some(v), label); }
}
fn edit_stim(state: &mut EditorState, app: &mut App, e: Entity, label: &str, f: impl FnOnce(&mut AiStimulusSource3D)) {
    if let Some(mut v) = app.world.get::<AiStimulusSource3D>(e).cloned() { f(&mut v); set_stim(state, app, e, Some(v), label); }
}
fn edit_veh(state: &mut EditorState, app: &mut App, e: Entity, label: &str, f: impl FnOnce(&mut Vehicle3D)) {
    if let Some(mut v) = app.world.get::<Vehicle3D>(e).cloned() { f(&mut v); set_veh(state, app, e, Some(v), label); }
}
fn edit_cloth(state: &mut EditorState, app: &mut App, e: Entity, label: &str, f: impl FnOnce(&mut Cloth3D)) {
    if let Some(mut v) = app.world.get::<Cloth3D>(e).cloned() { f(&mut v); set_cloth(state, app, e, Some(v), label); }
}
fn edit_soft(state: &mut EditorState, app: &mut App, e: Entity, label: &str, f: impl FnOnce(&mut SoftBody3D)) {
    if let Some(mut v) = app.world.get::<SoftBody3D>(e).cloned() { f(&mut v); set_soft(state, app, e, Some(v), label); }
}

const FOLDS: [&str; 6] = [
    "Fold_BehaviorTreeAgent3D",
    "Fold_AiPerception3D",
    "Fold_AiStimulusSource3D",
    "Fold_Vehicle3D",
    "Fold_Cloth3D",
    "Fold_SoftBody3D",
];

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(&fold) = FOLDS.iter().find(|&&f| f == name) {
        if !state.canvas_fields_folded.remove(fold) {
            state.canvas_fields_folded.insert(fold);
        }
        return true;
    }
    if let Some(kind) = menu_kind(name) {
        let parent = if state.open_menu == OpenMenu::HierContext { state.selected } else { None };
        create_entity(kind, state, app, parent);
        state.close_menus();
        return true;
    }
    let Some(entity) = state.inspected_entity() else {
        return matches!(
            name,
            ADD_BT_AGENT | ADD_PERCEPTION | ADD_STIMULUS | ADD_VEHICLE | ADD_CLOTH | ADD_SOFT_BODY
                | "Remove_BehaviorTreeAgent3D" | "Remove_AiPerception3D" | "Remove_AiStimulusSource3D"
                | "Remove_Vehicle3D" | "Remove_Cloth3D" | "Remove_SoftBody3D"
        );
    };
    match name {
        ADD_BT_AGENT => { if app.world.get::<BehaviorTreeAgent3D>(entity).is_none() { set_bt(state, app, entity, Some(BehaviorTreeAgent3D::default()), "Add Behavior Tree Agent 3D"); } state.close_menus(); }
        ADD_PERCEPTION => { if app.world.get::<AiPerception3D>(entity).is_none() { set_perc(state, app, entity, Some(AiPerception3D::default()), "Add AI Perception 3D"); } state.close_menus(); }
        ADD_STIMULUS => { if app.world.get::<AiStimulusSource3D>(entity).is_none() { set_stim(state, app, entity, Some(AiStimulusSource3D::default()), "Add AI Stimulus Source 3D"); } state.close_menus(); }
        ADD_VEHICLE => { if app.world.get::<Vehicle3D>(entity).is_none() { set_veh(state, app, entity, Some(Vehicle3D::default()), "Add Vehicle 3D"); } state.close_menus(); }
        ADD_CLOTH => { if app.world.get::<Cloth3D>(entity).is_none() { set_cloth(state, app, entity, Some(Cloth3D::default()), "Add Cloth 3D"); } state.close_menus(); }
        ADD_SOFT_BODY => { if app.world.get::<SoftBody3D>(entity).is_none() { set_soft(state, app, entity, Some(SoftBody3D::default()), "Add Soft Body 3D"); } state.close_menus(); }

        "Remove_BehaviorTreeAgent3D" => { set_bt(state, app, entity, None, "Remove Behavior Tree Agent 3D"); }
        "Remove_AiPerception3D" => { set_perc(state, app, entity, None, "Remove AI Perception 3D"); }
        "Remove_AiStimulusSource3D" => { set_stim(state, app, entity, None, "Remove AI Stimulus Source 3D"); }
        "Remove_Vehicle3D" => { set_veh(state, app, entity, None, "Remove Vehicle 3D"); }
        "Remove_Cloth3D" => { set_cloth(state, app, entity, None, "Remove Cloth 3D"); }
        "Remove_SoftBody3D" => { set_soft(state, app, entity, None, "Remove Soft Body 3D"); }

        "W12BtEnabledToggle" => edit_bt(state, app, entity, "Toggle Behavior Tree Agent", |v| v.enabled = !v.enabled),
        "W12BtPresetPatrol" => edit_bt(state, app, entity, "Load Patrol & Chase Preset", |v| {
            v.inline_tree = Some(me_ai::BehaviorTreeAsset::patrol_and_chase_preset());
        }),
        "W12BtPresetGuard" => edit_bt(state, app, entity, "Load Guard Alert Preset", |v| {
            v.inline_tree = Some(me_ai::BehaviorTreeAsset::guard_alert_preset());
        }),
        "W12BtClearTree" => edit_bt(state, app, entity, "Clear Behavior Tree", |v| {
            v.inline_tree = None;
            v.asset_guid = None;
            v.asset_path.clear();
        }),

        "W12PercEnabledToggle" => edit_perc(state, app, entity, "Toggle AI Perception", |v| v.enabled = !v.enabled),
        "W12PercRequireLosToggle" => edit_perc(state, app, entity, "Toggle Perception LOS", |v| v.config.require_line_of_sight = !v.config.require_line_of_sight),

        "W12StimEnabledToggle" => edit_stim(state, app, entity, "Toggle AI Stimulus Source", |v| v.enabled = !v.enabled),
        "W12StimVisibleToggle" => edit_stim(state, app, entity, "Toggle Stimulus Visible", |v| v.visible = !v.visible),
        "W12StimTeam_0" => edit_stim(state, app, entity, "Set Stimulus Team 0", |v| v.team_id = 0),
        "W12StimTeam_1" => edit_stim(state, app, entity, "Set Stimulus Team 1", |v| v.team_id = 1),
        "W12StimTeam_2" => edit_stim(state, app, entity, "Set Stimulus Team 2", |v| v.team_id = 2),

        "W12VehEnabledToggle" => edit_veh(state, app, entity, "Toggle Vehicle 3D", |v| v.enabled = !v.enabled),
        "W12VehHandbrake" => {
            if state.is_playing {
                if let Some(mut v) = app.world.get_mut::<Vehicle3D>(entity) {
                    v.handbrake = !v.handbrake;
                }
            } else {
                edit_veh(state, app, entity, "Toggle Vehicle Handbrake", |v| v.handbrake = !v.handbrake);
            }
        }

        "W12ClothEnabledToggle" => edit_cloth(state, app, entity, "Toggle Cloth 3D", |v| v.enabled = !v.enabled),
        "W12ClothCollideToggle" => edit_cloth(state, app, entity, "Toggle Cloth Collision", |v| v.collide_with_scene = !v.collide_with_scene),
        "W12ClothDoubleSidedToggle" => edit_cloth(state, app, entity, "Toggle Cloth Double Sided", |v| v.double_sided = !v.double_sided),
        "W12ClothCastShadowsToggle" => edit_cloth(state, app, entity, "Toggle Cloth Shadows", |v| v.cast_shadows = !v.cast_shadows),
        "W12ClothPinCycle" => edit_cloth(state, app, entity, "Cycle Cloth Pin Mode", |v| {
            v.pin_mode = match v.pin_mode {
                ClothPinMode::TopEdge => ClothPinMode::TopCorners,
                ClothPinMode::TopCorners => ClothPinMode::LeftEdge,
                ClothPinMode::LeftEdge => ClothPinMode::FourCorners,
                ClothPinMode::FourCorners => ClothPinMode::None,
                ClothPinMode::None | ClothPinMode::Custom => ClothPinMode::TopEdge,
            };
        }),

        "W12SoftEnabledToggle" => edit_soft(state, app, entity, "Toggle Soft Body 3D", |v| v.enabled = !v.enabled),
        "W12SoftCollideToggle" => edit_soft(state, app, entity, "Toggle Soft Body Collision", |v| v.collide_with_scene = !v.collide_with_scene),
        "W12SoftCastShadowsToggle" => edit_soft(state, app, entity, "Toggle Soft Body Shadows", |v| v.cast_shadows = !v.cast_shadows),
        "W12SoftShapeToggle" => edit_soft(state, app, entity, "Toggle Soft Body Shape", |v| {
            v.shape = match v.shape {
                SoftBodyShape::Box { .. } => SoftBodyShape::Sphere { radius: 0.5, rings: 8, sectors: 12 },
                SoftBodyShape::Sphere { .. } => SoftBodyShape::default(),
            };
        }),
        _ => return false,
    }
    true
}

pub(crate) fn slider_range(id: &str) -> Option<(f32, f32)> {
    let id = id.strip_suffix("_Val").unwrap_or(id);
    Some(match id {
        "W12BtTickInterval" => (0.0, 0.5),

        "W12PercVisionRange" => (1.0, 60.0),
        "W12PercVisionHalfAngle" => (5.0, 180.0),
        "W12PercPeripheralRange" => (0.0, 15.0),
        "W12PercHearingRange" => (0.0, 60.0),
        "W12PercMemoryDuration" => (0.5, 30.0),

        "W12StimVisMult" => (0.0, 3.0),
        "W12StimNoiseRadius" => (0.0, 40.0),
        "W12StimNoiseLoudness" => (0.0, 2.0),

        "W12VehEngineForce" => (1000.0, 30000.0),
        "W12VehBrakeForce" => (1000.0, 40000.0),
        "W12VehMaxSteer" => (5.0, 60.0),
        "W12VehAckermann" => (0.0, 1.0),
        "W12VehAntiRoll" => (0.0, 15000.0),
        "W12VehMaxSpeed" => (5.0, 100.0),
        "W12VehThrottle" => (-1.0, 1.0),
        "W12VehSteer" => (-1.0, 1.0),
        "W12VehBrake" => (0.0, 1.0),

        "W12ClothWidth" => (0.5, 10.0),
        "W12ClothHeight" => (0.5, 10.0),
        "W12ClothStretchComp" => (0.0, 0.05),
        "W12ClothBendComp" => (0.0, 0.5),
        "W12ClothDamping" => (0.0, 0.2),
        "W12ClothWindX" => (-10.0, 10.0),
        "W12ClothWindZ" => (-10.0, 10.0),
        "W12ClothWindTurb" => (0.0, 2.0),

        "W12SoftMass" => (0.5, 50.0),
        "W12SoftStretchComp" => (0.0, 0.05),
        "W12SoftVolumeComp" => (0.0, 0.02),
        "W12SoftDamping" => (0.0, 0.2),
        "W12SoftFriction" => (0.0, 1.0),
        _ => return None,
    })
}

pub(crate) fn is_slider(id: &str) -> bool {
    slider_range(id).is_some()
}

pub(crate) fn read_slider(app: &App, entity: Entity, id: &str) -> Option<f32> {
    let id = id.strip_suffix("_Val").unwrap_or(id);
    match id {
        "W12BtTickInterval" => Some(app.world.get::<BehaviorTreeAgent3D>(entity)?.tick_interval_secs),

        "W12PercVisionRange" => Some(app.world.get::<AiPerception3D>(entity)?.config.vision_range),
        "W12PercVisionHalfAngle" => Some(app.world.get::<AiPerception3D>(entity)?.config.vision_half_angle_deg),
        "W12PercPeripheralRange" => Some(app.world.get::<AiPerception3D>(entity)?.config.peripheral_range),
        "W12PercHearingRange" => Some(app.world.get::<AiPerception3D>(entity)?.config.hearing_range),
        "W12PercMemoryDuration" => Some(app.world.get::<AiPerception3D>(entity)?.config.memory_duration_secs),

        "W12StimVisMult" => Some(app.world.get::<AiStimulusSource3D>(entity)?.visibility_multiplier),
        "W12StimNoiseRadius" => Some(app.world.get::<AiStimulusSource3D>(entity)?.noise_radius),
        "W12StimNoiseLoudness" => Some(app.world.get::<AiStimulusSource3D>(entity)?.noise_loudness),

        "W12VehEngineForce" => Some(app.world.get::<Vehicle3D>(entity)?.engine_force_max),
        "W12VehBrakeForce" => Some(app.world.get::<Vehicle3D>(entity)?.brake_force_max),
        "W12VehMaxSteer" => Some(app.world.get::<Vehicle3D>(entity)?.max_steer_angle_deg),
        "W12VehAckermann" => Some(app.world.get::<Vehicle3D>(entity)?.ackermann_factor),
        "W12VehAntiRoll" => Some(app.world.get::<Vehicle3D>(entity)?.anti_roll_stiffness),
        "W12VehMaxSpeed" => Some(app.world.get::<Vehicle3D>(entity)?.max_speed_mps),
        "W12VehThrottle" => Some(app.world.get::<Vehicle3D>(entity)?.throttle),
        "W12VehSteer" => Some(app.world.get::<Vehicle3D>(entity)?.steer),
        "W12VehBrake" => Some(app.world.get::<Vehicle3D>(entity)?.brake),

        "W12ClothWidth" => Some(app.world.get::<Cloth3D>(entity)?.width),
        "W12ClothHeight" => Some(app.world.get::<Cloth3D>(entity)?.height),
        "W12ClothStretchComp" => Some(app.world.get::<Cloth3D>(entity)?.stretch_compliance),
        "W12ClothBendComp" => Some(app.world.get::<Cloth3D>(entity)?.bend_compliance),
        "W12ClothDamping" => Some(app.world.get::<Cloth3D>(entity)?.damping),
        "W12ClothWindX" => Some(app.world.get::<Cloth3D>(entity)?.wind_velocity[0]),
        "W12ClothWindZ" => Some(app.world.get::<Cloth3D>(entity)?.wind_velocity[2]),
        "W12ClothWindTurb" => Some(app.world.get::<Cloth3D>(entity)?.wind_turbulence),

        "W12SoftMass" => Some(app.world.get::<SoftBody3D>(entity)?.total_mass),
        "W12SoftStretchComp" => Some(app.world.get::<SoftBody3D>(entity)?.stretch_compliance),
        "W12SoftVolumeComp" => Some(app.world.get::<SoftBody3D>(entity)?.volume_compliance),
        "W12SoftDamping" => Some(app.world.get::<SoftBody3D>(entity)?.damping),
        "W12SoftFriction" => Some(app.world.get::<SoftBody3D>(entity)?.friction),
        _ => None,
    }
}

pub(crate) fn apply_slider_number(state: &mut EditorState, app: &mut App, id: &str, value: f32) -> bool {
    let bare = id.strip_suffix("_Val").unwrap_or(id);
    let Some((min, max)) = slider_range(bare) else { return false; };
    if !value.is_finite() {
        return false;
    }
    let span = (max - min).max(1e-6);
    let t = ((value - min) / span).clamp(0.0, 1.0);
    slider(bare, t, state, app)
}

pub(crate) fn slider(name: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("W12") {
        return false;
    }
    if !t.is_finite() {
        return true;
    }
    let t = t.clamp(0.0, 1.0);
    let Some(entity) = state.inspected_entity() else {
        return true;
    };
    if matches!(name, "W12VehThrottle" | "W12VehSteer" | "W12VehBrake") {
        if state.is_playing {
            if let Some(mut v) = app.world.get_mut::<Vehicle3D>(entity) {
                match name {
                    "W12VehThrottle" => v.throttle = t * 2.0 - 1.0,
                    "W12VehSteer" => v.steer = t * 2.0 - 1.0,
                    "W12VehBrake" => v.brake = t,
                    _ => {}
                }
            }
            return true;
        }
        edit_veh(state, app, entity, "Edit Vehicle Drive Input", |v| match name {
            "W12VehThrottle" => v.throttle = t * 2.0 - 1.0,
            "W12VehSteer" => v.steer = t * 2.0 - 1.0,
            "W12VehBrake" => v.brake = t,
            _ => {}
        });
        return true;
    }
    match name {
        "W12BtTickInterval" => edit_bt(state, app, entity, "Edit BT Tick Interval", |v| v.tick_interval_secs = t * 0.5),

        "W12PercVisionRange" => edit_perc(state, app, entity, "Edit Vision Range", |v| v.config.vision_range = 1.0 + t * 59.0),
        "W12PercVisionHalfAngle" => edit_perc(state, app, entity, "Edit Vision Half Angle", |v| v.config.vision_half_angle_deg = 5.0 + t * 175.0),
        "W12PercPeripheralRange" => edit_perc(state, app, entity, "Edit Peripheral Range", |v| v.config.peripheral_range = t * 15.0),
        "W12PercHearingRange" => edit_perc(state, app, entity, "Edit Hearing Range", |v| v.config.hearing_range = t * 60.0),
        "W12PercMemoryDuration" => edit_perc(state, app, entity, "Edit Memory Duration", |v| v.config.memory_duration_secs = 0.5 + t * 29.5),

        "W12StimVisMult" => edit_stim(state, app, entity, "Edit Visibility Multiplier", |v| v.visibility_multiplier = t * 3.0),
        "W12StimNoiseRadius" => edit_stim(state, app, entity, "Edit Noise Radius", |v| v.noise_radius = t * 40.0),
        "W12StimNoiseLoudness" => edit_stim(state, app, entity, "Edit Noise Loudness", |v| v.noise_loudness = t * 2.0),

        "W12VehEngineForce" => edit_veh(state, app, entity, "Edit Engine Force", |v| v.engine_force_max = 1000.0 + t * 29000.0),
        "W12VehBrakeForce" => edit_veh(state, app, entity, "Edit Brake Force", |v| v.brake_force_max = 1000.0 + t * 39000.0),
        "W12VehMaxSteer" => edit_veh(state, app, entity, "Edit Max Steer Deg", |v| v.max_steer_angle_deg = 5.0 + t * 55.0),
        "W12VehAckermann" => edit_veh(state, app, entity, "Edit Ackermann Factor", |v| v.ackermann_factor = t),
        "W12VehAntiRoll" => edit_veh(state, app, entity, "Edit Anti-Roll Stiffness", |v| v.anti_roll_stiffness = t * 15000.0),
        "W12VehMaxSpeed" => edit_veh(state, app, entity, "Edit Max Speed", |v| v.max_speed_mps = 5.0 + t * 95.0),

        "W12ClothWidth" => edit_cloth(state, app, entity, "Edit Cloth Width", |v| v.width = 0.5 + t * 9.5),
        "W12ClothHeight" => edit_cloth(state, app, entity, "Edit Cloth Height", |v| v.height = 0.5 + t * 9.5),
        "W12ClothStretchComp" => edit_cloth(state, app, entity, "Edit Cloth Stretch Compliance", |v| v.stretch_compliance = t * 0.05),
        "W12ClothBendComp" => edit_cloth(state, app, entity, "Edit Cloth Bend Compliance", |v| v.bend_compliance = t * 0.5),
        "W12ClothDamping" => edit_cloth(state, app, entity, "Edit Cloth Damping", |v| v.damping = t * 0.2),
        "W12ClothWindX" => edit_cloth(state, app, entity, "Edit Cloth Wind X", |v| v.wind_velocity[0] = t * 20.0 - 10.0),
        "W12ClothWindZ" => edit_cloth(state, app, entity, "Edit Cloth Wind Z", |v| v.wind_velocity[2] = t * 20.0 - 10.0),
        "W12ClothWindTurb" => edit_cloth(state, app, entity, "Edit Cloth Wind Turbulence", |v| v.wind_turbulence = t * 2.0),

        "W12SoftMass" => edit_soft(state, app, entity, "Edit Soft Body Mass", |v| v.total_mass = 0.5 + t * 49.5),
        "W12SoftStretchComp" => edit_soft(state, app, entity, "Edit Soft Body Stretch Compliance", |v| v.stretch_compliance = t * 0.05),
        "W12SoftVolumeComp" => edit_soft(state, app, entity, "Edit Soft Body Volume Compliance", |v| v.volume_compliance = t * 0.02),
        "W12SoftDamping" => edit_soft(state, app, entity, "Edit Soft Body Damping", |v| v.damping = t * 0.2),
        "W12SoftFriction" => edit_soft(state, app, entity, "Edit Soft Body Friction", |v| v.friction = t),
        _ => return false,
    }
    true
}
