//! Editor entry points for spawning and attaching 2D particle emitters.

use crate::menu_engine::{MenuEntry, item_ex, submenu};
use crate::state::{EditorState, FocusPanel, ViewportTab};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::transaction::{ParticleEdit, SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use me_vfx::ParticleSystem2D;

pub(crate) const TITLE: &str = "Particle System 2D";
pub(crate) const CREATE: &str = "CreateParticle2D";
pub(crate) const ATTACH: &str = "AddParticle2D";

pub(crate) fn creation_entry(playing: bool) -> MenuEntry {
    item_ex(CREATE, Some(ic::SPARKLES), TITLE, if playing { "Locked during Play" } else { "" }, !playing, false)
}

pub(crate) fn component_menu(state: &EditorState, app: &App, entity: Option<Entity>, command: &str) -> MenuEntry {
    let reason = attachment_error(state, app, entity).unwrap_or_default();
    submenu("comp-effects", Some(ic::SPARKLES), "Effects", vec![
        item_ex(command, Some(ic::SPARKLES), TITLE, reason, reason.is_empty(), false),
        crate::inspector_particle_3d::add_entry(state, app, entity, command != ATTACH),
    ])
}

pub(crate) fn writable(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && !state.locked_entities.contains(&entity.to_bits())
}

fn attachment_error(state: &EditorState, app: &App, entity: Option<Entity>) -> Option<&'static str> {
    if state.is_playing { return Some("Locked during Play"); }
    let Some(entity) = entity.filter(|&entity| app.world.get_entity(entity).is_ok()) else { return Some("Select a GameObject"); };
    if !writable(state, entity) { return Some("GameObject is locked"); }
    app.world.get::<ParticleSystem2D>(entity).map(|_| "Already added")
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        CREATE => {
            if !state.is_playing { create(state, app); }
        }
        ATTACH | "InspAddParticle2D" => {
            let entity = if name == ATTACH { state.selected } else { state.inspected_entity() };
            if let Some(reason) = attachment_error(state, app, entity) {
                state.status_message = reason.into();
            } else if let Some(entity) = entity {
                edit(state, app, entity, "Add Particle System 2D", ParticleEdit::Attach);
                state.particle_inspector.expand();
            }
        }
        _ => return false,
    }
    true
}

fn create(state: &mut EditorState, app: &mut App) {
    let point = state.scene_ctx_point_2d.take().unwrap_or(state.cam_target);
    let local = LocalTransform { translation: [state.snap_val(point.x, false), state.snap_val(point.y, false), 0.0], ..LocalTransform::IDENTITY };
    let sibling_index = crate::canvas_ops::next_sibling(&app.world, None);
    let batch = TransactionBatch { label: "Create Particle System 2D".into(), ops: vec![SceneOp::SpawnParticle2D { local, sibling_index }] };
    if let Some(entities) = state.commit_tx(app, batch) {
        state.select_entity(entities.first().copied(), app);
        state.particle_inspector.expand();
        state.set_rect_tool(true);
        state.scene_is_iso = false;
        state.viewport_tab = ViewportTab::Scene;
        state.focus_panel = FocusPanel::Scene;
        state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    }
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, edit: ParticleEdit) -> bool {
    if !writable(state, entity) { return false; }
    if let ParticleEdit::Replace(value) = &edit && app.world.get::<ParticleSystem2D>(entity) == Some(value.as_ref()) { return true; }
    let op = SceneOp::EditParticle2D { entity_bits: entity.to_bits(), edit };
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }).is_some()
}
