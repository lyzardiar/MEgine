use crate::canvas_ops::edit_op;
use crate::state::EditorState;
use me_app::App;
use me_ecs::Entity;
use me_scene::{CanvasComponentEdit as Edit, SceneActive, SceneLayer, SceneOp, SceneStatic, SceneTag, TransactionBatch};

pub(crate) fn active(app: &App, e: Entity) -> bool { app.world.get::<SceneActive>(e).is_none_or(|v| v.0) }
pub(crate) fn is_static(app: &App, e: Entity) -> bool { app.world.get::<SceneStatic>(e).is_some_and(|v| v.0) }
pub(crate) fn is_static_all(app: &App, e: Entity) -> bool {
    if let Some(flags) = app.world.get::<me_scene::SceneStaticFlags>(e) {
        flags.is_all()
    } else {
        is_static(app, e)
    }
}
pub(crate) fn tag(app: &App, e: Entity) -> &str { app.world.get::<SceneTag>(e).filter(|t| !t.0.is_empty()).map_or("Untagged", |t| &t.0) }
pub(crate) fn layer(app: &App, e: Entity) -> u8 { app.world.get::<SceneLayer>(e).map_or(0, |l| l.0) }

pub(crate) fn common<'a, T: PartialEq>(state: &EditorState, app: &'a App, read: impl Fn(&'a App, Entity) -> T) -> Option<T> {
    common_for(state.inspected_entities(), app, read)
}

pub(crate) fn common_for<'a, T: PartialEq>(targets: &[Entity], app: &'a App, read: impl Fn(&'a App, Entity) -> T) -> Option<T> {
    let (&first, rest) = targets.split_first()?;
    let value = read(app, first);
    rest.iter().all(|&e| read(app, e) == value).then_some(value)
}

pub(crate) enum Change { ToggleActive, ToggleStatic, Tag(&'static str), Layer(u8) }

pub(crate) fn apply(state: &mut EditorState, app: &mut App, change: Change, hierarchy: bool) {
    let targets = if hierarchy { state.selected_entities() } else { state.inspected_entities() };
    if targets.is_empty() { return; }
    if targets.iter().any(|&e| state.locked_entities.contains(&e.to_bits()) || app.world.get_entity(e).is_err()) {
        state.status_message = "Selection contains a locked or missing GameObject".into();
        return;
    }
    let (label, enabled) = match change {
        Change::ToggleActive => ("Set Active", !targets.iter().all(|&e| active(app, e))),
        Change::ToggleStatic => ("Set Static", !targets.iter().all(|&e| is_static_all(app, e))),
        Change::Tag(_) => ("Set Tag", false),
        Change::Layer(_) => ("Set Layer", false),
    };
    let mut ops = Vec::new();
    let mut deactivate = Vec::new();
    for &e in targets {
        ops.push(match change {
            Change::ToggleActive if active(app, e) != enabled => {
                if state.is_playing && !enabled { deactivate.push(e); }
                edit_op(e, Edit::Active(Some(SceneActive(enabled))))
            }
            Change::ToggleStatic => {
                let already_matches = if enabled {
                    is_static_all(app, e)
                } else {
                    !is_static(app, e) && app.world.get::<me_scene::SceneStaticFlags>(e).is_none_or(|f| f.is_empty())
                };
                if already_matches { continue; }
                edit_op(e, Edit::Static(Some(SceneStatic(enabled))))
            }
            Change::Tag(next) if tag(app, e) != next => edit_op(e, Edit::Tag(Some(SceneTag(next.into())))),
            Change::Layer(next) if layer(app, e) != next => {
                let physics_3d = crate::inspector_components::physics_3d::has_physics(&app.world, e);
                if (state.is_playing || state.is_paused) && (physics_3d || crate::physics_2d::has_physics(&app.world, e)) {
                    state.status_message = "Stop Play Mode to change physics layers".into();
                    return;
                }
                if physics_3d { SceneOp::SetSceneLayer { entity_bits: e.to_bits(), layer: next } }
                else { edit_op(e, Edit::Layer(Some(next))) }
            }
            _ => continue,
        });
    }
    if !ops.is_empty() && state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some() {
        for e in deactivate { me_scene::SceneScriptHost::invalidate_deactivated_particle_targets(&mut app.world, e); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::SceneStaticFlags;

    #[test]
    fn multi_select_toggle_static_promotes_partial_flags_to_everything() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let a = app.world.spawn((
            SceneStatic(true),
            SceneStaticFlags(SceneStaticFlags::CONTRIBUTE_GI),
        )).id();
        let b = app.world.spawn((
            SceneStatic(false),
            SceneStaticFlags(SceneStaticFlags::NOTHING),
        )).id();
        state.select_entities(crate::selection::Selection::group(vec![a, b]), &app);

        apply(&mut state, &mut app, Change::ToggleStatic, false);
        assert_eq!(app.world.get::<SceneStaticFlags>(a).copied(), Some(SceneStaticFlags(SceneStaticFlags::EVERYTHING)));
        assert_eq!(app.world.get::<SceneStaticFlags>(b).copied(), Some(SceneStaticFlags(SceneStaticFlags::EVERYTHING)));

        apply(&mut state, &mut app, Change::ToggleStatic, false);
        assert_eq!(app.world.get::<SceneStaticFlags>(a).copied(), Some(SceneStaticFlags(SceneStaticFlags::NOTHING)));
        assert_eq!(app.world.get::<SceneStaticFlags>(b).copied(), Some(SceneStaticFlags(SceneStaticFlags::NOTHING)));
    }
}
