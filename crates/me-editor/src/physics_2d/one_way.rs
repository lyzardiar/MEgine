//! Authoring commands and reversible pointer edits for One-Way Platform 2D.

use super::{Field, SOLID};
use crate::canvas_ops::{edit_components, next_sibling};
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{EditorState, FocusPanel, OpenMenu, ViewportTab};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World};
use me_physics::{BodyKind, Collider2D, OneWayPlatform2D, RigidBody2D, TilemapCollider2D};
use me_render::SpriteRenderer;
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawn};
use me_scene::{SceneOp, TransactionBatch};
use me_ui::UiRect;
use me_ui::icons::lucide as ic;

const CREATE: &str = "Menu_Create2DOneWayPlatform";
const TITLE: &str = "Physics One-Way Platform";
pub(crate) const ADD: &str = "P2Add_OneWayPlatform2D";
pub(super) const FOLD: &str = "P2FoldOneWay";
pub(super) const ARC_SLIDER: &str = "Slider_P2OneWayArc";
pub(super) const PEN_SCRUB: &str = "P2OneWayPenScrub";
pub(super) const PRESETS: [(&str, &str, [f32; 2]); 4] = [
    ("P2OneWayPreset_Up", "Up", [0.0, 1.0]), ("P2OneWayPreset_Down", "Down", [0.0, -1.0]),
    ("P2OneWayPreset_Left", "Left", [-1.0, 0.0]), ("P2OneWayPreset_Right", "Right", [1.0, 0.0]),
];

pub(super) fn is_field(field: Field) -> bool {
    matches!(field, Field::OneWayUp | Field::OneWayArc | Field::OneWayPenetration)
}

pub(super) fn present(world: &World, entity: Entity) -> bool { world.get::<OneWayPlatform2D>(entity).is_some() }

pub(super) fn sensor(world: &World, entity: Entity) -> bool {
    world.get::<Collider2D>(entity).is_some_and(|c| c.is_sensor) || world.get::<TilemapCollider2D>(entity).is_some_and(|c| c.is_sensor)
}

pub(super) fn add_diagnostics(app: &mut App, issues: &mut std::collections::HashSet<(Entity, &'static str)>) {
    let mut query = app.world.query::<(Entity, &OneWayPlatform2D)>();
    for (entity, platform) in query.iter(&app.world) {
        if !valid_up(platform.local_up) { issues.insert((entity, "InvalidOneWayNormal2D")); }
        if platform.enabled && EditorState::is_entity_active(app, entity) && sensor(&app.world, entity) {
            issues.insert((entity, "OneWayOnSensorIgnored"));
        }
    }
}

pub(crate) fn sync_after_edit(state: &mut EditorState, app: &mut App) {
    if state.is_playing { return; }
    let present = app.world.query_filtered::<Entity, me_ecs::With<OneWayPlatform2D>>().iter(&app.world).next().is_some();
    let previously_present = std::mem::replace(&mut state.physics_ui.one_way_synced, present);
    if present || previously_present { me_physics::sync_bodies_and_colliders_2d(&mut app.world); }
}

pub(super) fn valid_up(up: [f32; 2]) -> bool {
    OneWayPlatform2D { local_up: up, ..Default::default() }.has_valid_local_up()
}

pub(super) fn validate(field: Field, value: f32) -> Result<f32, &'static str> {
    match field {
        Field::OneWayArc if !(1.0..=180.0).contains(&value) => Err("Surface Arc must be between 1 and 180"),
        Field::OneWayPenetration if !(0.0..=4.0).contains(&value) => Err("Max Penetration must be between 0 and 4"),
        _ => Ok(value),
    }
}

pub(super) fn read(field: Field, world: &World, entity: Entity) -> Option<([f32; 2], bool)> {
    let platform = world.get::<OneWayPlatform2D>(entity)?;
    let values = match field {
        Field::OneWayUp => platform.local_up,
        Field::OneWayArc => [platform.surface_arc_deg, 0.0],
        Field::OneWayPenetration => [platform.max_penetration, 0.0],
        _ => return None,
    };
    Some((values, platform.enabled))
}

pub(super) fn field_edit(field: Field, world: &World, entity: Entity, values: [f32; 2]) -> Option<Edit> {
    let before = *world.get::<OneWayPlatform2D>(entity)?;
    let mut after = before;
    match field {
        Field::OneWayUp => after.local_up = OneWayPlatform2D { local_up: values, ..before }.sanitized().local_up,
        Field::OneWayArc => after.surface_arc_deg = values[0],
        Field::OneWayPenetration => after.max_penetration = values[0],
        _ => return None,
    }
    changed(before, after).then_some(Edit::OneWayPlatform2D(Some(after)))
}

fn changed(before: OneWayPlatform2D, after: OneWayPlatform2D) -> bool {
    let differs = |a: f32, b: f32| a != b && a.to_bits() != b.to_bits();
    before.enabled != after.enabled || differs(before.local_up[0], after.local_up[0]) || differs(before.local_up[1], after.local_up[1])
        || differs(before.surface_arc_deg, after.surface_arc_deg) || differs(before.max_penetration, after.max_penetration)
}

pub(super) fn creation_entry(playing: bool) -> MenuEntry {
    item_ex(CREATE, Some(ic::PACKAGE), TITLE, if playing { "Read-only while playing" } else { "" }, !playing, false)
}

pub(super) fn component_entry(state: &EditorState, app: &App) -> MenuEntry {
    let reason = add_reason(state, app);
    item_ex(ADD, Some(ic::PACKAGE), "One-Way Platform 2D", reason, reason.is_empty(), false)
}

fn add_target(state: &EditorState) -> Option<Entity> {
    if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() }
}

fn add_reason(state: &EditorState, app: &App) -> &'static str {
    if state.is_playing { return "Read-only while playing"; }
    let Some(entity) = add_target(state).filter(|&e| app.world.get::<LocalTransform>(e).is_some()) else { return "Select an object"; };
    if app.world.get::<me_physics::CompositeCollider2D>(entity).is_some() { return super::composite::GROUP_CONFLICT; }
    if present(&app.world, entity) { "Already added" } else { "" }
}

pub(super) fn picker_entries() -> Vec<MenuEntry> {
    [("P2OneWayReset", "Reset"), ("P2OneWayFlip", "Flip Local Up (180°)"), ("P2RemoveOneWay", "Remove Component")]
        .into_iter().map(|(id, label)| item(id, None, label, "")).collect()
}

fn create(state: &mut EditorState, app: &mut App) {
    let point = state.scene_ctx_point_2d.take().unwrap_or(state.cam_target);
    let local = LocalTransform {
        translation: [state.snap_val(point.x, false), state.snap_val(point.y, false), 0.0],
        scale: [4.0, 0.4, 1.0], ..Default::default()
    };
    let components = vec![
        Edit::Sprite(Some(SpriteRenderer { color: SOLID, ..Default::default() })),
        Edit::RigidBody2D(Some(RigidBody2D { kind: BodyKind::Fixed, ..Default::default() })),
        Edit::Collider2D(Some(Collider2D { friction: 0.8, restitution: 0.0, ..Default::default() })),
        Edit::OneWayPlatform2D(Some(OneWayPlatform2D::default())),
    ];
    let record = CanvasSpawn { name: TITLE.into(), local, sibling_index: next_sibling(&app.world, None), components, ..Default::default() };
    let batch = TransactionBatch { label: format!("Create {TITLE}"), ops: vec![SceneOp::SpawnCanvas(vec![record])] };
    let Some(entity) = state.commit_tx(app, batch).and_then(|entities| entities.first().copied()) else { return; };
    state.scene_is_iso = false;
    state.scene_is_2d = true;
    state.rect_tool = false;
    state.viewport_tab = ViewportTab::Scene;
    for fold in ["P2FoldBody", "P2FoldCollider", FOLD] { state.canvas_fields_folded.remove(fold); }
    state.focus_panel = FocusPanel::Scene;
    state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    state.select_entity(Some(entity), app);
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    if name == CREATE {
        if !state.is_playing { create(state, app); }
        return true;
    }
    if name == ADD {
        let target = add_target(state).filter(|_| add_reason(state, app).is_empty());
        state.close_menus();
        if let Some(entity) = target {
            edit_components(state, app, entity, "Add One-Way Platform 2D", [Edit::OneWayPlatform2D(Some(OneWayPlatform2D::default()))]);
            state.canvas_fields_folded.remove(FOLD);
        }
        return true;
    }
    let preset = PRESETS.iter().find(|(id, ..)| *id == name);
    if !name.starts_with("P2OneWay") && name != "P2RemoveOneWay" { return false; }
    if state.is_playing { return true; }
    let Some(entity) = state.inspected_entity() else { return true; };
    let Some(before) = app.world.get::<OneWayPlatform2D>(entity).copied() else { return true; };
    let mut after = before;
    match name {
        "P2OneWayMenu" => { state.open_menu = OpenMenu::CanvasPicker; state.canvas_picker = Some(name.into()); }
        "P2OneWayEnabled" => after.enabled ^= true,
        "P2OneWayReset" => after = OneWayPlatform2D::default(),
        "P2OneWayFlip" => after.local_up = before.sanitized().local_up.map(|v| -v),
        "P2RemoveOneWay" => edit_components(state, app, entity, "Remove One-Way Platform 2D", [Edit::OneWayPlatform2D(None)]),
        "P2OneWayAddBoxColBtn" => {
            if before.enabled && app.world.get::<Collider2D>(entity).is_none() && app.world.get::<TilemapCollider2D>(entity).is_none() {
                edit_components(state, app, entity, "Add Box Collider 2D", [Edit::Collider2D(Some(Collider2D::default()))]);
                state.canvas_fields_folded.remove("P2FoldCollider");
            }
        }
        "P2OneWayConvertSolidBtn" if before.enabled => convert_solid(state, app, entity),
        _ => {
            if let Some(&(_, _, up)) = preset.filter(|_| before.enabled) {
                let effective = before.sanitized().local_up;
                if !valid_up(before.local_up) || (effective[0] - up[0]).hypot(effective[1] - up[1]) >= 1e-4 { after.local_up = up; }
            }
        }
    }
    commit_change(state, app, entity, before, after);
    true
}

fn convert_solid(state: &mut EditorState, app: &mut App, entity: Entity) {
    let collider = app.world.get::<Collider2D>(entity).filter(|c| c.is_sensor)
        .map(|c| Edit::Collider2D(Some(Collider2D { is_sensor: false, ..c.clone() })));
    let tilemap = app.world.get::<TilemapCollider2D>(entity).filter(|c| c.is_sensor)
        .map(|c| Edit::TilemapCollider2D(Some(TilemapCollider2D { is_sensor: false, ..*c })));
    if collider.is_some() || tilemap.is_some() {
        edit_components(state, app, entity, "Disable Is Trigger", collider.into_iter().chain(tilemap));
    }
}

fn commit_change(state: &mut EditorState, app: &mut App, entity: Entity, before: OneWayPlatform2D, after: OneWayPlatform2D) {
    if changed(before, after) { edit_components(state, app, entity, "Edit One-Way Platform 2D", [Edit::OneWayPlatform2D(Some(after))]); }
}

pub(super) struct SliderBefore {
    entity: Entity,
    platform: OneWayPlatform2D,
    start_x: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum OneWayDrag { Arc(UiRect), Penetration }

impl OneWayDrag {
    pub(crate) fn update(self, x: f32, state: &EditorState, app: &mut App) {
        let Some(before) = state.physics_ui.one_way_drag.as_ref().filter(|_| !state.is_playing) else { return; };
        let Some(mut platform) = app.world.get_mut::<OneWayPlatform2D>(before.entity) else { return; };
        match self {
            Self::Arc(rect) => platform.surface_arc_deg = 1.0 + ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0) * 179.0,
            Self::Penetration => {
                let steps = ((x - before.start_x) / 3.0).trunc();
                let initial = before.platform.sanitized().max_penetration;
                platform.max_penetration = if steps == 0.0 { before.platform.max_penetration } else { (initial * 100.0 + steps).round().clamp(0.0, 400.0) / 100.0 };
            }
        }
    }
}

pub(crate) fn begin_drag(name: &str, rect: UiRect, x: f32, state: &mut EditorState, app: &mut App) -> Option<OneWayDrag> {
    let drag = match name {
        ARC_SLIDER => OneWayDrag::Arc(rect),
        PEN_SCRUB => OneWayDrag::Penetration,
        _ => return None,
    };
    finish_drag(state, app, false);
    let entity = state.inspected_entity().filter(|_| !state.is_playing)?;
    let platform = app.world.get::<OneWayPlatform2D>(entity).copied().filter(|p| p.enabled)?;
    state.physics_ui.one_way_drag = Some(SliderBefore { entity, platform, start_x: x });
    state.focus_panel = FocusPanel::Inspector;
    state.close_menus();
    drag.update(x, state, app);
    Some(drag)
}

pub(crate) fn finish_drag(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(before) = state.physics_ui.one_way_drag.take() else { return false; };
    if let Some(mut live) = app.world.get_mut::<OneWayPlatform2D>(before.entity) {
        let after = *live;
        if changed(before.platform, after) { *live = before.platform; }
        if commit && !state.is_playing { commit_change(state, app, before.entity, before.platform, after); }
    }
    true
}

pub(crate) fn cancel_for_play(state: &mut EditorState, app: &mut App) {
    finish_drag(state, app, false);
    if super::has_one_way_draft(state) { super::cancel_draft(state); }
}

pub(crate) fn adjust_slider(step: f32, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(entity) = state.inspected_entity().filter(|_| !state.is_playing)
        && let Some(before) = app.world.get::<OneWayPlatform2D>(entity).copied().filter(|p| p.enabled) {
        let after = OneWayPlatform2D { surface_arc_deg: (before.sanitized().surface_arc_deg + step).clamp(1.0, 180.0), ..before };
        commit_change(state, app, entity, before, after);
    }
    true
}
